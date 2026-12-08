#![expect(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use super::{find, walk};

#[test]
fn mount_free_tree_has_no_boundary() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("nested/deeper")).unwrap();
    fs::write(root.path().join("nested/file"), b"bytes").unwrap();
    assert_eq!(find(root.path()).unwrap(), None);
}

#[test]
fn missing_root_cannot_be_established() {
    let root = tempfile::tempdir().unwrap();
    assert!(find(&root.path().join("absent")).is_err());
}

#[test]
fn walk_reports_a_nested_boundary_and_does_not_descend_into_it() {
    let root = tempfile::tempdir().unwrap();
    let mounted = root.path().join("a/mounted");
    fs::create_dir_all(mounted.join("inside")).unwrap();
    let mut visited = Vec::new();
    let found = walk(root.path(), &mut |metadata| {
        visited.push(metadata.clone());
        metadata.is_dir() && visited.len() == 2
    })
    .unwrap();
    assert_eq!(found, Some(mounted));
    assert_eq!(visited.len(), 2);
}

#[cfg(unix)]
#[test]
fn walk_does_not_follow_symbolic_links() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    fs::create_dir(outside.path().join("beyond")).unwrap();
    std::os::unix::fs::symlink(outside.path(), root.path().join("link")).unwrap();
    let mut entries = 0;
    walk(root.path(), &mut |_| {
        entries += 1;
        false
    })
    .unwrap();
    assert_eq!(entries, 1);
}

#[cfg(unix)]
mod mount_table {
    use std::path::{Path, PathBuf};

    use super::super::{decode_mount_path, mount_point_under};

    const TABLE: &[u8] = b"22 1 0:21 / / rw shared:1 - ext4 /dev/sda1 rw\n\
        40 22 0:30 / /home/user/skills\\040dir/one/sub rw - tmpfs tmpfs rw\n\
        41 22 0:31 / /home/user/skills\\040dir/one-other rw - tmpfs tmpfs rw\n";

    #[test]
    fn decodes_kernel_octal_escapes() {
        assert_eq!(
            decode_mount_path(b"/a\\040b\\011c\\012d\\134e"),
            PathBuf::from("/a b\tc\nd\\e")
        );
        assert_eq!(decode_mount_path(b"/x\\04"), PathBuf::from("/x\\04"));
        assert_eq!(decode_mount_path(b"/x\\09y"), PathBuf::from("/x\\09y"));
    }

    #[test]
    fn finds_an_escaped_mount_point_below_the_root() {
        assert_eq!(
            mount_point_under(TABLE, Path::new("/home/user/skills dir/one")),
            Some(PathBuf::from("/home/user/skills dir/one/sub"))
        );
    }

    #[test]
    fn ignores_a_sibling_sharing_the_root_prefix() {
        let table = TABLE
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.ends_with(b"/sub rw - tmpfs tmpfs rw"))
            .collect::<Vec<_>>();
        assert_eq!(
            mount_point_under(&table.join(&b'\n'), Path::new("/home/user/skills dir/one")),
            None
        );
    }

    #[test]
    fn reads_past_a_non_utf8_mount_point() {
        let mut table = b"50 22 0:40 / /media/\xff\xfe rw - vfat /dev/sdb1 rw\n".to_vec();
        table.extend_from_slice(TABLE);
        assert_eq!(
            mount_point_under(&table, Path::new("/home/user/skills dir/one")),
            Some(PathBuf::from("/home/user/skills dir/one/sub"))
        );
    }

    #[test]
    fn treats_a_mounted_root_as_a_boundary() {
        assert_eq!(
            mount_point_under(TABLE, Path::new("/home/user/skills dir/one-other")),
            Some(PathBuf::from("/home/user/skills dir/one-other"))
        );
    }
}

#[test]
fn root_itself_is_not_reported_by_the_walk() {
    let root = tempfile::tempdir().unwrap();
    assert_eq!(walk(Path::new(root.path()), &mut |_| true).unwrap(), None);
}
