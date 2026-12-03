//! Create the workspace with its final DACL before staging anything inside it.

use std::fs::{self, OpenOptions};
use std::io;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt as _;
use std::os::windows::fs::OpenOptionsExt as _;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{LocalFree, ERROR_SUCCESS};
use windows_sys::Win32::Security::Authorization::{
    SetEntriesInAclW, EXPLICIT_ACCESS_W, SET_ACCESS, TRUSTEE_IS_SID, TRUSTEE_IS_USER, TRUSTEE_W,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, InitializeSecurityDescriptor, SetSecurityDescriptorControl,
    SetSecurityDescriptorDacl, TokenUser, ACL, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR,
    SECURITY_MAX_SID_SIZE, SE_DACL_PROTECTED, SUB_CONTAINERS_AND_OBJECTS_INHERIT, TOKEN_QUERY,
    TOKEN_USER,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, GetVolumeInformationByHandleW, FILE_ALL_ACCESS, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_READ_ATTRIBUTES,
};
use windows_sys::Win32::System::SystemServices::{
    FILE_PERSISTENT_ACLS, SECURITY_DESCRIPTOR_REVISION,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub(super) fn create(workspace: &Path) -> io::Result<()> {
    let workspace = std::path::absolute(workspace)?;
    let (Some(parent), Some(name)) = (workspace.parent(), workspace.file_name()) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a workspace name",
        ));
    };
    // canonicalize supplies a verbatim Windows path, including for long paths and UNC shares.
    let parent = fs::canonicalize(parent)?;
    require_persistent_acls(&parent).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("check destination ACL support: {error}"),
        )
    })?;
    let mut path: Vec<u16> = parent.join(name).as_os_str().encode_wide().collect();
    if path.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "workspace path contains NUL",
        ));
    }
    path.push(0);

    let acl = private_acl().map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("build protected workspace DACL: {error}"),
        )
    })?;
    let mut descriptor = SECURITY_DESCRIPTOR::default();
    let ptr = (&raw mut descriptor).cast();
    // SAFETY: this absolute descriptor and its protected DACL outlive CreateDirectoryW.
    // Leave the owner, group and audit ACL at the operating system defaults.
    unsafe {
        check(InitializeSecurityDescriptor(
            ptr,
            SECURITY_DESCRIPTOR_REVISION,
        ))?;
        check(SetSecurityDescriptorDacl(ptr, 1, acl.0, 0))?;
        check(SetSecurityDescriptorControl(
            ptr,
            SE_DACL_PROTECTED,
            SE_DACL_PROTECTED,
        ))?;
    }
    let attributes = SECURITY_ATTRIBUTES {
        nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).map_err(io::Error::other)?,
        lpSecurityDescriptor: ptr,
        bInheritHandle: 0,
    };
    // SAFETY: the terminated path and the descriptor referenced by attributes outlive the call.
    check(unsafe { CreateDirectoryW(path.as_ptr(), &raw const attributes) })
}

pub(super) fn require_persistent_acls(parent: &Path) -> io::Result<()> {
    let directory = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(parent)?;
    let mut flags = 0;
    // SAFETY: directory is open, flags is writable, and the unused outputs are optional.
    check(unsafe {
        GetVolumeInformationByHandleW(
            directory.as_raw_handle(),
            null_mut(),
            0,
            null_mut(),
            null_mut(),
            &raw mut flags,
            null_mut(),
            0,
        )
    })?;
    if flags & FILE_PERSISTENT_ACLS == 0 {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "choose a destination filesystem that enforces persistent ACLs",
        ));
    }
    Ok(())
}

struct PrivateAcl(*mut ACL);

impl Drop for PrivateAcl {
    fn drop(&mut self) {
        // SAFETY: SetEntriesInAclW allocated this ACL for release with LocalFree.
        unsafe { LocalFree(self.0.cast()) };
    }
}

// GetTokenInformation writes the TOKEN_USER header followed by its variable-sized SID.
#[repr(C)]
struct TokenUserBuffer {
    user: TOKEN_USER,
    sid_storage: [u8; SECURITY_MAX_SID_SIZE as usize],
}

fn private_acl() -> io::Result<PrivateAcl> {
    let mut token = null_mut();
    // SAFETY: the process pseudo-handle is valid and token is a writable out-parameter.
    check(unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) })?;
    // SAFETY: OpenProcessToken returned a new handle owned by this function.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    let mut buffer = TokenUserBuffer {
        user: TOKEN_USER::default(),
        sid_storage: [0; SECURITY_MAX_SID_SIZE as usize],
    };
    let mut token_size = 0;
    // SAFETY: the aligned buffer holds a TOKEN_USER and the largest legal SID. It stays
    // in place until SetEntriesInAclW has copied the SID into the DACL.
    check(unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            (&raw mut buffer).cast(),
            u32::try_from(size_of::<TokenUserBuffer>()).map_err(io::Error::other)?,
            &raw mut token_size,
        )
    })?;
    let user = TRUSTEE_W {
        TrusteeForm: TRUSTEE_IS_SID,
        TrusteeType: TRUSTEE_IS_USER,
        ptstrName: buffer.user.User.Sid.cast(),
        ..TRUSTEE_W::default()
    };
    let grant = EXPLICIT_ACCESS_W {
        grfAccessPermissions: FILE_ALL_ACCESS,
        grfAccessMode: SET_ACCESS,
        grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        Trustee: user,
    };
    let mut acl = null_mut();
    // SAFETY: the sole grant references the live user SID; the returned ACL owns its copy.
    let status = unsafe { SetEntriesInAclW(1, &raw const grant, null(), &raw mut acl) };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status.cast_signed()));
    }
    Ok(PrivateAcl(acl))
}

fn check(success: i32) -> io::Result<()> {
    if success == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
