#Requires -Version 5
# bzr-skill installer (PowerShell). Copies skill folders into agent skill directories.
#
# Run one installer at a time per destination, including bzr skills install.
[CmdletBinding()]
param(
    [ValidateSet('standard', 'bob', 'codex', 'claude', 'all')]
    [string]$Agent,
    [switch]$DryRun,
    [switch]$Force,
    [switch]$Uninstall,
    [switch]$List,
    [switch]$Help
)

$ErrorActionPreference = 'Stop'
$script:Failed = $false
$ScriptDir = if ($MyInvocation.MyCommand -is [Management.Automation.ExternalScriptInfo]) {
    Split-Path -Parent $MyInvocation.MyCommand.Path
}
$script:SkillsSrc = if ($ScriptDir) { Join-Path (Split-Path -Parent $ScriptDir) 'content/skills' }
$script:VersionFile = if ($ScriptDir) { Join-Path $ScriptDir 'VERSION' }
$Sentinel = '.bzr-skill-managed'
$DestRoot = if ($env:BZR_SKILL_DEST_ROOT) { $env:BZR_SKILL_DEST_ROOT } else { $HOME }
$AgentsDir = Join-Path $DestRoot '.agents/skills'
$ClaudeDir = Join-Path $DestRoot '.claude/skills'
$script:TmpFetchDir = $null
$script:SourceCommitOverride = $null

function Show-Usage {
    @"
bzr-skill installer (PowerShell)

Usage: install.ps1 -Agent <standard|bob|codex|claude|all> [-DryRun] [-Force] [-Uninstall] [-List]

Targets (-Agent):
  standard | bob | codex  -> $AgentsDir
  claude                  -> $ClaudeDir
  all                     -> both

Options:
  -DryRun    show the plan without writing
  -Force     overwrite a foreign same-named folder (never overrides symlink guard)
  -Uninstall remove skill folders this installer owns
  -List      show which bzr skills are installed where (and stale ones)
  -Help      this message

Env:
  BZR_SKILL_DEST_ROOT   destination root (default: `$HOME); used by tests.
"@ | Write-Output
}

function Get-Destinations {
    param([string]$AgentName)
    switch ($AgentName) {
        { $_ -in 'standard', 'bob', 'codex' } { return @($AgentsDir) }
        'claude' { return @($ClaudeDir) }
        'all' { return @($AgentsDir, $ClaudeDir) }
        default { throw "unknown agent: $AgentName" }
    }
}

function Get-SourceVersion {
    if ($VersionFile -and (Test-Path -LiteralPath $VersionFile)) {
        (Get-Content -LiteralPath $VersionFile -First 1).Trim()
    } else {
        'unknown'
    }
}

function Get-SourceCommit {
    if ($script:SourceCommitOverride) { return $script:SourceCommitOverride }
    $commit = (& git -C $ScriptDir rev-parse --short HEAD 2>$null)
    if (-not $commit) { $commit = 'unknown' }
    return $commit
}

# Decide local vs remote; in remote mode download+extract and repoint script vars.
function Resolve-SkillsSrc {
    $ref = if ($env:BZR_SKILL_REF) { $env:BZR_SKILL_REF } else { 'main' }
    $url = if ($env:BZR_SKILL_TARBALL_URL) { $env:BZR_SKILL_TARBALL_URL } `
        else { "https://codeload.github.com/randomparity/bzr/zip/$ref" }

    if ($SkillsSrc -and -not $env:BZR_SKILL_TARBALL_URL -and -not $env:BZR_SKILL_REF) {
        if (Test-Path (Join-Path $SkillsSrc 'bzr-reference') -PathType Container) { return }
    }

    [Net.ServicePointManager]::SecurityProtocol = `
        [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $script:TmpFetchDir = Join-Path ([IO.Path]::GetTempPath()) ("bzr-skill." + [Guid]::NewGuid())
    New-Item -ItemType Directory -Path $script:TmpFetchDir -Force | Out-Null
    $zip = Join-Path $script:TmpFetchDir 'skills.zip'
    if ($url -match '^https?://') {
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zip
    } else {
        $path = $url -replace '^file://', ''
        if (-not (Test-Path $path)) { throw "tarball not found: $path" }
        Copy-Item $path $zip
    }
    Expand-Archive -Path $zip -DestinationPath $script:TmpFetchDir -Force
    $found = Get-ChildItem -Path $script:TmpFetchDir -Recurse -Directory -Filter skills |
        Where-Object { $_.Parent.Name -eq 'content' -and
            (Test-Path (Join-Path $_.FullName 'bzr-reference')) } |
        Select-Object -First 1
    if ($found) {
        $versionFile = Join-Path (Split-Path -Parent (Split-Path -Parent $found.FullName)) `
            'agent-skills/VERSION'
    } else {
        $found = Get-ChildItem -Path $script:TmpFetchDir -Recurse -Directory -Filter skills |
            Where-Object { $_.Parent.Name -eq 'agent-skills' -and
                (Test-Path (Join-Path $_.FullName 'bzr-reference')) } |
            Select-Object -First 1
        if (-not $found) {
            $message = 'downloaded archive has no content/skills/bzr-reference '
            throw ($message + 'or agent-skills/skills/bzr-reference')
        }
        $versionFile = Join-Path $found.Parent.FullName 'VERSION'
    }
    $script:SkillsSrc = $found.FullName
    $script:VersionFile = $versionFile
    $script:SourceCommitOverride = if ($env:BZR_SKILL_REF) { "remote:$($env:BZR_SKILL_REF)" } `
        elseif ($env:BZR_SKILL_TARBALL_URL) { 'remote:url' } else { "remote:$ref" }
}

function Test-SkillName {
    param([string]$Name)
    $Name -cmatch '\A[a-z0-9]+(-[a-z0-9]+)*\z'
}

# Return the payload's skills in ordinal order (ADR 0154). Top-level dot entries and
# directories without files are ignored; any other entry stops the run.
function Get-PayloadSkills {
    $invalid = [IO.FileAttributes]::Directory -bor [IO.FileAttributes]::ReparsePoint
    $names = [Collections.Generic.List[string]]::new()
    foreach ($entry in Get-ChildItem -LiteralPath $script:SkillsSrc -Force) {
        if ($entry.Name.StartsWith('.')) { continue }
        $isDir = ($entry.Attributes -band $invalid) -eq [IO.FileAttributes]::Directory
        if ($isDir -and -not (Get-ChildItem -LiteralPath $entry.FullName -Recurse -File -Force)) {
            continue
        }
        $entrypoint = $null
        if ($isDir) {
            $entrypoint = Get-ChildItem -LiteralPath $entry.FullName -Force |
                Where-Object { $_.Name -ceq 'SKILL.md' -and -not ($_.Attributes -band $invalid) }
        }
        if (-not (Test-SkillName $entry.Name) -or -not $entrypoint) {
            throw "payload entry is not a skill directory with SKILL.md: $($entry.FullName)"
        }
        $names.Add($entry.Name)
    }
    if ($names.Count -eq 0) { throw "payload has no skills: $script:SkillsSrc" }
    $sorted = $names.ToArray()
    [Array]::Sort($sorted, [StringComparer]::Ordinal)
    $sorted
}

# True when the folder's sentinel passes the binary's sentinel reader for $Skill
# (src/skills/installer.rs parse_sentinel): at most one BOM, CR only before LF. Lines
# outside printable ASCII are also rejected (ADR 0163).
function Test-SentinelOwns {
    param([string]$Folder, [string]$Skill, [switch]$Replacement)
    $path = Join-Path $Folder $Sentinel
    $invalid = [IO.FileAttributes]::Directory -bor [IO.FileAttributes]::ReparsePoint
    $attributes = Get-EntryAttributes $path
    if ($null -eq $attributes -or ($attributes -band $invalid)) { return $false }
    if ([IO.FileInfo]::new($path).Length -gt 16384) { return $false }
    try {
        $bytes = [IO.File]::ReadAllBytes($path)
    } catch {
        if ($Replacement) { throw "cannot read ownership sentinel '$path': $_" }
        return $false
    }
    try {
        $text = [Text.UTF8Encoding]::new($false, $true).GetString($bytes)
    } catch [Text.DecoderFallbackException] {
        return $false
    }
    # Compare the code point: Windows PowerShell 5.1 has no StartsWith(char) overload and
    # its culture-aware string overload treats U+FEFF as ignorable, matching every string.
    if ($text.Length -gt 0 -and [int]$text[0] -eq 0xFEFF) { $text = $text.Substring(1) }
    $lines = $text -split "`n"
    $fields = [Collections.Generic.Dictionary[string, string]]::new([StringComparer]::Ordinal)
    for ($i = 0; $i -lt $lines.Count; $i++) {
        $line = $lines[$i]
        $last = $i -eq $lines.Count - 1
        if ($last -and $line.Length -eq 0) { break }
        if ($line.EndsWith([string][char]13, [StringComparison]::Ordinal)) {
            if ($last) { return $false }
            $line = $line.Substring(0, $line.Length - 1)
        }
        if ($line -cnotmatch '\A([\x20-\x39\x3b-\x7e]+): ([\x20-\x7e]+)\z') { return $false }
        $key = $Matches[1]
        if ($fields.ContainsKey($key)) { return $false }
        $fields[$key] = $Matches[2]
    }
    foreach ($key in 'managed-by', 'installed-skill', 'source-version', 'source-commit') {
        if (-not $fields.ContainsKey($key)) { return $false }
    }
    return ($fields['managed-by'] -ceq 'bzr-skill' -and $fields['installed-skill'] -ceq $Skill)
}

# Return the bzr-owned skills in one destination, in ordinal order.
function Get-DiscoveredSkills {
    param([string]$Dest)
    if (-not (Test-Path -LiteralPath $Dest -PathType Container)) { return @() }
    $names = foreach ($entry in Get-ChildItem -LiteralPath $Dest -Directory -Force) {
        if ((Test-SkillName $entry.Name) -and -not (Test-IsSymlink $entry.FullName) -and
            (Test-SentinelOwns $entry.FullName $entry.Name)) {
            $entry.Name
        }
    }
    $sorted = [string[]]@($names)
    [Array]::Sort($sorted, [StringComparer]::Ordinal)
    $sorted
}

# Read the directory entry itself, including dangling links. Permission and I/O
# errors propagate to the caller, which knows whether the old tree is detached.
function Get-EntryAttributes {
    param([string]$Path)
    try {
        return [IO.File]::GetAttributes($Path)
    } catch [IO.FileNotFoundException], [IO.DirectoryNotFoundException] {
        return $null
    }
}

function Test-IsSymlink {
    param([string]$Path)
    $nativePath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path)
    $attributes = Get-EntryAttributes $nativePath
    return [bool]($attributes -band [IO.FileAttributes]::ReparsePoint)
}

# SECURITY GUARD: Refuse if the destination dir or any ancestor down from DestRoot is a
# symlink/reparse-point. This prevents home-directory-escape attacks where an attacker
# plants a symlink in the path to redirect writes outside the intended tree.
# Mirrors reject_symlink_path in install.sh. -Force does NOT bypass this check.
function Assert-NoSymlinkPath {
    param([string]$Dir)
    $d = $Dir
    $root = [IO.Path]::GetPathRoot($d)
    while ($d -and $d -ne $DestRoot -and $d -ne $root) {
        if (Test-IsSymlink $d) {
            throw "refusing ${Dir}: '$d' is a symlink/reparse-point (escape guard)"
        }
        $d = Split-Path -Parent $d
    }
}

function Write-Sentinel {
    param([string]$Folder, [string]$Skill)
    @(
        'managed-by: bzr-skill',
        "installed-skill: $Skill",
        "source-version: $(Get-SourceVersion)",
        "source-commit: $(Get-SourceCommit)"
    ) | Set-Content -LiteralPath (Join-Path $Folder $Sentinel) -Encoding UTF8
}

function Write-InstallError {
    # Write-Error with $ErrorActionPreference='Stop' throws immediately, bypassing
    # 'return $false'. Use this wrapper to emit to stderr without throwing.
    param([string]$Message)
    [Console]::Error.WriteLine("install: ERROR $Message")
}

function New-ReplacementWorkspace {
    param([string]$Path)
    if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) {
        & mkdir -m 700 -- $Path
        if ($LASTEXITCODE -ne 0) { throw "mkdir '$Path' exited $LASTEXITCODE" }
        if ($IsLinux) {
            try {
                $owner = & id -u
                if ($LASTEXITCODE -ne 0) { throw "id exited $LASTEXITCODE" }
                $metadata = & stat -c '%u:%a:%A' -- $Path
                if ($LASTEXITCODE -ne 0 -or $metadata -cnotmatch "^${owner}:(0|[0-7]?[0-7]00):d") {
                    throw 'unexpected directory owner, mode, or file type'
                }
            } catch {
                $reason = "cannot verify private reservation '$Path': $_; select a destination supporting private user-owned directories"
                try { [IO.Directory]::Delete($Path) }
                catch { throw "$reason; cannot remove empty reservation: $_" }
                throw $reason
            }
        }
        return
    }

    # DirectoryInfo.Create succeeds on a pre-existing directory. CreateDirectoryW
    # installs the DACL at creation and reports a collision without claiming it.
    if (-not ('BzrSkillWorkspace' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

public static class BzrSkillWorkspace {
    [StructLayout(LayoutKind.Sequential)]
    private struct SecurityAttributes {
        public int Length;
        public IntPtr Descriptor;
        public int InheritHandle;
    }

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)]
    private static extern bool CreateDirectoryW(string path, ref SecurityAttributes attributes);

    public static void Create(string path, byte[] descriptor) {
        GCHandle pin = GCHandle.Alloc(descriptor, GCHandleType.Pinned);
        try {
            var attributes = new SecurityAttributes {
                Length = Marshal.SizeOf(typeof(SecurityAttributes)),
                Descriptor = pin.AddrOfPinnedObject()
            };
            if (!CreateDirectoryW(path, ref attributes))
                throw new Win32Exception(Marshal.GetLastWin32Error());
        } finally {
            pin.Free();
        }
    }
}
'@
    }
    $owner = [Security.Principal.WindowsIdentity]::GetCurrent().User
    $inheritance = [Security.AccessControl.InheritanceFlags]'ContainerInherit, ObjectInherit'
    $acl = [Security.AccessControl.DirectorySecurity]::new()
    $acl.SetSecurityDescriptorSddlForm("D:P(A;OICI;FA;;;$($owner.Value))")
    $nativePath = $Path
    if (-not $Path.StartsWith('\\?\')) {
        $nativePath = if ($Path.StartsWith('\\')) { '\\?\UNC\' + $Path.Substring(2) }
        else { '\\?\' + $Path }
    }
    [BzrSkillWorkspace]::Create($nativePath, $acl.GetSecurityDescriptorBinaryForm())
    try {
        $actual = Get-Acl -LiteralPath $Path
        $rules = $actual.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])
        if (-not $actual.AreAccessRulesProtected -or $rules.Count -ne 1 -or
            $rules[0].IdentityReference -ne $owner -or $rules[0].FileSystemRights -ne 'FullControl' -or
            $rules[0].AccessControlType -ne 'Allow' -or $rules[0].InheritanceFlags -ne $inheritance) {
            throw "cannot confirm private workspace permissions on '$Path'"
        }
    } catch {
        $cause = $_
        try { [IO.Directory]::Delete($Path) }
        catch { throw "$cause. Could not remove empty workspace '$Path': $_" }
        throw $cause
    }
}

function Set-InstalledInheritance {
    param([string]$Path)
    if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) { return }
    $ErrorActionPreference = 'Stop'

    # A directory DACL update can propagate to its children. Check the whole
    # installed tree first, while the installer is the sole writer.
    $entries = [Collections.Generic.List[IO.FileSystemInfo]]::new()
    $entries.Add([IO.DirectoryInfo]::new($Path))
    for ($i = 0; $i -lt $entries.Count; $i++) {
        $entry = $entries[$i]
        if ([IO.File]::GetAttributes($entry.FullName) -band [IO.FileAttributes]::ReparsePoint) {
            throw "cannot reset inheritance across reparse point '$($entry.FullName)'"
        }
        if ($entry -is [IO.DirectoryInfo]) {
            $entries.AddRange($entry.GetFileSystemInfos())
        }
    }

    foreach ($entry in $entries) {
        $acl = if ($entry -is [IO.DirectoryInfo]) {
            [Security.AccessControl.DirectorySecurity]::new()
        } else {
            [Security.AccessControl.FileSecurity]::new()
        }
        # An empty, unprotected DACL makes Windows derive the ACEs from this parent.
        $acl.SetAccessRuleProtection($false, $false)
        if ($PSVersionTable.PSEdition -eq 'Core') {
            [IO.FileSystemAclExtensions]::SetAccessControl($entry, $acl)
        } else {
            $entry.SetAccessControl($acl)
        }
    }
}

function Test-ReplacementCandidate {
    param($Context, [string]$Path, [switch]$Detached)
    $attributes = Get-EntryAttributes $Path
    if ($null -eq $attributes) {
        if ($Detached) {
            $Context.Diagnostics.Add("detached entry missing at '$Path'")
            return 'unknown'
        }
        return 'absent'
    }
    if ($attributes -band [IO.FileAttributes]::ReparsePoint) {
        $Context.Diagnostics.Add("refusing symlink/reparse-point '$Path'")
        return 'failed'
    }
    if (-not ($attributes -band [IO.FileAttributes]::Directory)) {
        $Context.Diagnostics.Add("refusing non-directory '$Path'")
        return 'failed'
    }
    $skill = [IO.Path]::GetFileName($Context.Target)
    if ($Force) {
        # Force waives ownership only when the marker's metadata is known.
        $null = Get-EntryAttributes (Join-Path $Path $Sentinel)
    } elseif (-not (Test-SentinelOwns $Path $skill -Replacement)) {
        $Context.Diagnostics.Add("refusing foreign folder '$Path' (invalid sentinel); use -Force")
        return 'failed'
    }
    if (-not $Detached) {
        $reason = Get-MountBoundaryReason $Path
        if ($reason) {
            $Context.Diagnostics.Add("refusing '$Path': cannot establish mount-free ownership: $reason")
            return 'failed'
        }
    }
    return 'ok'
}

function Move-ReplacementEntry {
    param([string]$From, [string]$To, [IO.FileAttributes]$Attributes)
    # Unlike Move-Item, these primitives always use the exact destination name.
    if ($Attributes -band [IO.FileAttributes]::Directory) {
        [IO.Directory]::Move($From, $To)
    } else {
        [IO.File]::Move($From, $To)
    }
}

function Invoke-ReplacementMove {
    param($Context, [string]$From, [string]$To)
    $source = Get-EntryAttributes $From
    if ($null -eq $source) {
        $Context.Diagnostics.Add("move '$From' to '$To': source missing")
        return 'unknown'
    }
    if ($null -ne (Get-EntryAttributes $To)) {
        $Context.Diagnostics.Add("move '$From' to '$To': destination occupied")
        return 'failed'
    }
    try {
        Move-ReplacementEntry $From $To $source
        return 'ok'
    } catch {
        $Context.Diagnostics.Add("move '$From' to '$To': $_")
        if ($null -ne (Get-EntryAttributes $From) -and $null -eq (Get-EntryAttributes $To)) {
            return 'failed'
        }
        return 'unknown'
    }
}

function Remove-ReplacementTree {
    param([string]$Path)
    # Directory.Delete removes nested directory reparse points as entries, including
    # on Windows PowerShell 5, where recursive provider removal can follow them.
    [IO.Directory]::Delete($Path, $true)
}

# Return the first entry below $Path that another mount owns, or $null (ADR 0149).
# Throws when the check cannot complete.
function Find-MountBoundary {
    param([string]$Path)
    if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) {
        # The program travels on stdin and the path in the environment: legacy native
        # argument passing (pwsh 7.0-7.2, or opted into later) rewrites embedded quotes.
        $program = (Get-MountBoundaryProgram) + "`n" +
            'mount_boundary "$BZR_MOUNT_BOUNDARY_ROOT" /proc/self/mountinfo'
        $saved = $env:BZR_MOUNT_BOUNDARY_ROOT
        $env:BZR_MOUNT_BOUNDARY_ROOT = $Path
        try {
            $found = @($program | & /bin/sh -s)
        } finally {
            $env:BZR_MOUNT_BOUNDARY_ROOT = $saved
        }
        if ($LASTEXITCODE -ne 0) { throw "mount check for '$Path' exited $LASTEXITCODE" }
        if ($found.Count) { return $found[0] }
        return $null
    }
    # A volume mounted in a folder is a directory reparse point; so are junctions and
    # directory links, which the walk cannot tell apart without the reparse tag.
    $pending = [Collections.Generic.Queue[IO.DirectoryInfo]]::new()
    $pending.Enqueue([IO.DirectoryInfo]::new($Path))
    while ($pending.Count) {
        foreach ($entry in $pending.Dequeue().GetDirectories()) {
            if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) { return $entry.FullName }
            $pending.Enqueue($entry)
        }
    }
    return $null
}

# Explain why $Path cannot be removed as one mount, or return $null when it can.
function Get-MountBoundaryReason {
    param([string]$Path)
    try {
        $boundary = Find-MountBoundary $Path
    } catch {
        return "cannot inspect mounts: $_"
    }
    if ($null -ne $boundary) { return "'$boundary' is on another mount" }
    return $null
}

function Invoke-ReplacementOperation {
    param($Context, [string]$State)
    try {
        switch ($State) {
            'inspect' { return Test-ReplacementCandidate $Context $Context.Target }
            'detach' { return Invoke-ReplacementMove $Context $Context.Target $Context.Aside }
            'recheck' { return Test-ReplacementCandidate $Context $Context.Aside -Detached }
            { $_ -in 'activate_new', 'activate_existing' } {
                return Invoke-ReplacementMove $Context $Context.Stage $Context.Target
            }
            { $_ -in 'inherit_new', 'inherit_old' } {
                try {
                    Set-InstalledInheritance $Context.Target
                    return 'ok'
                } catch {
                    $Context.Diagnostics.Add("apply destination permissions to '$($Context.Target)': $_")
                    return 'failed'
                }
            }
            'restore' { return Invoke-ReplacementMove $Context $Context.Aside $Context.Target }
            { $_ -in 'clean_stage', 'discard_aside' } {
                $path = if ($State -eq 'clean_stage') { $Context.Stage } else { $Context.Aside }
                if ($State -eq 'discard_aside') {
                    # The replacement committed; a backup holding another mount is kept.
                    $reason = Get-MountBoundaryReason $path
                    if ($reason) {
                        $Context.Diagnostics.Add("replacement committed; retained previous skill at '$path': $reason; unmount or move it, then remove the directory")
                        return 'failed'
                    }
                }
                try {
                    Remove-ReplacementTree $path
                    return 'ok'
                } catch {
                    $Context.Diagnostics.Add("remove '$path': $_")
                    if ($null -eq (Get-EntryAttributes $path)) { return 'unknown' }
                    return 'failed'
                }
            }
            default { throw "unexpected operation '$State'" }
        }
    } catch {
        $Context.Diagnostics.Add("${State}: $_")
        if ($State -eq 'inspect') { return 'failed' }
        return 'unknown'
    }
}

function Format-ReplacementLocations {
    param($Context)
    foreach ($name in 'Target', 'Stage', 'Aside') {
        $path = $Context[$name]
        try {
            $attributes = Get-EntryAttributes $path
            $status = if ($null -eq $attributes) { 'absent' } else { "present ($attributes)" }
        } catch {
            $status = "uninspectable ($_)"
        }
        "${name} '$path' $status"
    }
}

# BEGIN GENERATED REPLACEMENT
function Get-ReplacementNext {
    param([string]$State, [string]$Outcome)
    switch ("${State}:$Outcome") {
        'inspect:absent' { return 'activate_new' }
        'inspect:ok' { return 'detach' }
        'inspect:failed' { return 'clean_stage' }
        'detach:ok' { return 'recheck' }
        'detach:failed' { return 'clean_stage' }
        'recheck:ok' { return 'activate_existing' }
        'recheck:failed' { return 'restore' }
        'activate_new:ok' { return 'inherit_new' }
        'activate_new:failed' { return 'clean_stage' }
        'activate_existing:ok' { return 'inherit_old' }
        'activate_existing:failed' { return 'restore' }
        'inherit_new:ok' { return 'success' }
        'inherit_new:failed' { return 'success' }
        'inherit_new:unknown' { return 'success' }
        'inherit_old:ok' { return 'discard_aside' }
        'inherit_old:failed' { return 'discard_aside' }
        'inherit_old:unknown' { return 'discard_aside' }
        'restore:ok' { return 'clean_stage' }
        'restore:failed' { return 'preserve' }
        'clean_stage:ok' { return 'failure' }
        'clean_stage:failed' { return 'failure' }
        'discard_aside:ok' { return 'success' }
        'discard_aside:failed' { return 'warning' }
        'discard_aside:unknown' { return 'warning' }
        default { return 'preserve' }
    }
}

function Get-MacStagingAclProgram {
    @'
// Read the destination ACL using macOS JavaScript for Automation and libSystem.
// The standalone installers embed this same program so a raw download can run it.
function run(argv) {
    ObjC.bindFunction("chdir", ["int", ["string"]]);
    ObjC.bindFunction("__error", ["int *", []]);
    ObjC.bindFunction("geteuid", ["unsigned int", []]);
    ObjC.bindFunction("acl_get_file", ["void *", ["string", "int"]]);
    ObjC.bindFunction("acl_to_text", ["void *", ["void *", "long *"]]);
    ObjC.bindFunction("acl_free", ["int", ["void *"]]);

    if ($.chdir(argv[0]) !== 0) throw new Error("cannot enter destination");
    const errno = $.__error();
    const nil = $.NSValue.valueWithPointer(null);
    checkVolumeOwnership(nil);
    const acl = $.acl_get_file(".", 0x100); // ACL_TYPE_EXTENDED
    const readError = errno[0];
    if ($.NSValue.valueWithPointer(acl).isEqualToValue(nil)) {
        // Darwin returns ENOENT for an existing directory without an extended ACL.
        if (readError === 2) return;
        throw new Error("cannot read destination ACL (errno " + readError + ")");
    }
    try {
        const length = Ref();
        const text = $.acl_to_text(acl, length);
        if ($.NSValue.valueWithPointer(text).isEqualToValue(nil)) throw new Error("cannot read ACL entries");
        try {
            const bytes = $.NSData.dataWithBytesLength(text, length[0]);
            const entries = ObjC.unwrap($.NSString.alloc.initWithDataEncoding(bytes, 4)).trim().split("\n");
            checkEntries(entries, String($.geteuid()));
        } finally {
            $.acl_free(text);
        }
    } finally {
        $.acl_free(acl);
    }
}

// Darwin's attrlist contains a bitmap count and five 32-bit attribute sets.
// ATTR_VOL_INFO | ATTR_VOL_MOUNTFLAGS returns the byte length and one flags word.
function checkVolumeOwnership(nil) {
    ObjC.bindFunction("calloc", ["unsigned int *", ["unsigned long", "unsigned long"]]);
    ObjC.bindFunction("free", ["void", ["void *"]]);
    ObjC.bindFunction("getattrlist", ["int", ["string", "void *", "void *", "unsigned long", "unsigned long"]]);
    const request = $.calloc(6, 4);
    const result = $.calloc(2, 4);
    try {
        if ($.NSValue.valueWithPointer(request).isEqualToValue(nil)
            || $.NSValue.valueWithPointer(result).isEqualToValue(nil)) {
            throw new Error("cannot reserve memory for the volume ownership check");
        }
        request[0] = 5; // ATTR_BIT_MAP_COUNT, followed by a zero reserved field
        request[2] = 0x80004000; // ATTR_VOL_INFO | ATTR_VOL_MOUNTFLAGS
        if ($.getattrlist(".", request, result, 8, 0) !== 0 || result[0] !== 8) {
            throw new Error("cannot read destination volume ownership flags; select an ownership-enabled volume");
        }
        if ((result[1] & 0x00200000) !== 0) { // MNT_IGNORE_OWNERSHIP
            throw new Error("destination volume ignores ownership; select an ownership-enabled volume");
        }
    } finally {
        $.free(result);
        $.free(request);
    }
}

function checkEntries(entries, owner) {
    const header = /^!#acl 1(?: (?:defer_inherit|no_inherit)(?:,(?:defer_inherit|no_inherit))?)?$/;
    if (!header.test(entries.shift())) throw new Error("unrecognized ACL format");
    const modifying = new Set(["write", "append", "delete", "delete_child", "writeattr",
        "writeextattr", "writesecurity", "chown", "add_file", "add_subdirectory"]);
    const readonly = new Set(["read", "execute", "readattr", "readextattr", "readsecurity",
        "list", "search", "synchronize"]);
    for (const line of entries) {
        const fields = line.split(":");
        // acl_to_text omits the final colon for a native ACE with no rights.
        const emptyRights = fields.length === 5 && /^(?:user|group)$/.test(fields[0])
            && /^\d+$/.test(fields[3]) && /^(?:allow|deny)(?:,|$)/.test(fields[4]);
        const rights = emptyRights ? [] : fields.pop().split(",").filter(Boolean);
        if (rights.some(right => !modifying.has(right) && !readonly.has(right))) {
            throw new Error("unrecognized ACL right");
        }
        const flags = fields.pop().split(",");
        if (flags[0] !== "allow" && flags[0] !== "deny") throw new Error("unrecognized ACL entry");
        const inheritable = flags.includes("file_inherit") || flags.includes("directory_inherit");
        const own = fields[0] === "user" && fields[fields.length - 1] === owner;
        const permitsModification = rights.some(right => modifying.has(right));
        if (permitsModification && flags[0] === "allow" && inheritable && !own) {
            throw new Error("an inheritable ACL grants access to another principal; " +
                "use a private destination or adjust its inheritable ACL");
        }
    }
}
'@
}

function Get-MountBoundaryProgram {
    @'
# Print entries at or below $1 that another mount owns (ADR 0149). $2 is the Linux mount table.
# Exit 0 without output when the tree is mount-free; nonzero when the check cannot complete.
# The standalone installers embed this same function so a raw download can run it.
mount_boundary() {
  case $1 in -*) set -- "./$1" "$2" ;; esac
  mount_boundary_system=$(uname -s) || return 1
  if [ "$mount_boundary_system" = Linux ]; then
    mount_boundary_root=$(CDPATH='' cd -P -- "$1" && pwd -P) || return 1
    case $mount_boundary_root in *'
'*)
      echo "mount_boundary: cannot match a path containing a newline: $1" >&2
      return 1
      ;;
    esac
    # mountinfo escapes space, tab, newline and backslash as octal; compare in that form.
    MOUNT_BOUNDARY_ROOT=$(printf '%s\n' "$mount_boundary_root" |
      sed 's/\\/\\134/g; s/ /\\040/g; s/	/\\011/g') awk '
      $5 == ENVIRON["MOUNT_BOUNDARY_ROOT"] ||
        index($5, ENVIRON["MOUNT_BOUNDARY_ROOT"] "/") == 1 { print $5 }' "$2" || return 1
  fi
  if stat -c %d / >/dev/null 2>&1; then
    mount_boundary_format=-c
  else
    mount_boundary_format=-f
  fi
  mount_boundary_device=$(stat "$mount_boundary_format" %d "$1") || return 1
  find "$1" -type d ! -exec sh -c 'test "$(stat "$1" %d "$2")" = "$0"' \
    "$mount_boundary_device" "$mount_boundary_format" {} \; -print -prune
}
'@
}
# END GENERATED REPLACEMENT

function Test-MacStagingPermissions {
    param([string]$Path)
    $saved = $env:BZR_MAC_STAGING_ROOT
    try {
        $env:BZR_MAC_STAGING_ROOT = $Path
        $program = (Get-MacStagingAclProgram) + "`n" +
            'const inspectDestination = run; run = function () { ' +
            'ObjC.bindFunction("getenv", ["string", ["string"]]); ' +
            'inspectDestination([$.getenv("BZR_MAC_STAGING_ROOT")]); };'
        $program | & /usr/bin/osascript -l JavaScript - *> $null
        return $LASTEXITCODE -eq 0
    } catch {
        return $false
    } finally {
        $env:BZR_MAC_STAGING_ROOT = $saved
    }
}

function Install-Skill {
    param([string]$Skill, [string]$Dest)

    $src = Join-Path $SkillsSrc $Skill
    $destPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Dest)
    $workspace = Join-Path $destPath (".bzr-skill.$Skill." + [Guid]::NewGuid())
    $context = @{
        Target = Join-Path $destPath $Skill
        Stage = Join-Path $workspace 'stage'
        Aside = Join-Path $workspace 'aside'
        Diagnostics = [Collections.Generic.List[string]]::new()
    }
    try {
        New-ReplacementWorkspace $workspace
    } catch {
        Write-InstallError "reserve '$workspace': $_"
        return $false
    }

    try {
        Copy-Item -LiteralPath $src -Destination $context.Stage -Recurse -Force -ErrorAction Stop
        $invalid = [IO.FileAttributes]::Directory -bor [IO.FileAttributes]::ReparsePoint
        # A skill's direct tests/ directory is checkout-only, as in build.rs (ADR 0151).
        $tests = Join-Path $context.Stage 'tests'
        $testsKind = Get-EntryAttributes $tests
        if ($null -ne $testsKind -and ($testsKind -band $invalid) -eq [IO.FileAttributes]::Directory) {
            Remove-Item -LiteralPath $tests -Recurse -Force -ErrorAction Stop
        }
        $staged = Get-EntryAttributes $context.Stage
        if ($null -eq $staged -or -not ($staged -band [IO.FileAttributes]::Directory) -or
            ($staged -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'staged copy requires a directory'
        }
        $marker = Get-EntryAttributes (Join-Path $context.Stage $Sentinel)
        if ($null -ne $marker -and ($marker -band $invalid)) {
            throw 'staged ownership sentinel must be a regular file'
        }
        Write-Sentinel $context.Stage $Skill
        $entry = Get-EntryAttributes (Join-Path $context.Stage 'SKILL.md')
        if ($null -eq $entry -or ($entry -band $invalid)) {
            throw 'staged copy requires a regular SKILL.md'
        }
    } catch {
        Write-InstallError "stage '$src' in '$workspace': $_"
        try { Remove-ReplacementTree $workspace }
        catch { Write-InstallError "clean staging workspace '$workspace': $_" }
        return $false
    }

    $state = 'inspect'
    while ($state -notin 'success', 'failure', 'warning', 'preserve') {
        $outcome = Invoke-ReplacementOperation $context $state
        $next = Get-ReplacementNext $state ([string]$outcome)
        if ($next -eq 'preserve') { $context.Diagnostics.Add("${state}: outcome '$outcome'") }
        $state = $next
    }
    if ($state -eq 'preserve') {
        $context.Diagnostics.Add((@(Format-ReplacementLocations $context) -join ', '))
    } elseif ($state -ne 'warning') {
        # Delete only an empty reservation. Failed cleanup can leave recoverable bytes.
        try { [IO.Directory]::Delete($workspace) }
        catch {
            $context.Diagnostics.Add("remove empty workspace '$workspace': $_")
        }
    }
    $message = $context.Diagnostics -join '; '
    if ($state -in 'failure', 'preserve') {
        Write-InstallError "replace '$($context.Target)': $message"
        return $false
    }
    if ($message) {
        [Console]::Error.WriteLine("install: WARNING installed '$($context.Target)': $message")
    }
    return $true
}

function Invoke-WithDestinationLock {
    param([string]$DestPath, [scriptblock]$Operation)

    # No pid. Both POSIX and Rust refuse a missing pid (ADR 0164).
    $lockPath = Join-Path $DestPath '.bzr-skill.lock'
    $ownerPath = Join-Path $lockPath ([Guid]::NewGuid())
    try {
        New-ReplacementWorkspace $lockPath
    } catch {
        Write-InstallError "cannot reserve destination lock '$lockPath': $_"
        $script:Failed = $true
        return
    }
    try {
        [void][IO.Directory]::CreateDirectory($ownerPath)
    } catch {
        $cause = $_
        try { [IO.Directory]::Delete($lockPath) }
        catch { throw "cannot mark destination lock '$lockPath': $cause. Cleanup failed: $_" }
        throw "cannot mark destination lock '$lockPath': $cause"
    }

    try {
        & $Operation
    } finally {
        try {
            [IO.Directory]::Delete($ownerPath)
            [IO.Directory]::Delete($lockPath)
        } catch {
            throw "cannot release destination lock '$lockPath': $_. Inspect the contents."
        }
    }
}

function Invoke-Install {
    param([string[]]$Dests)

    $skills = Get-PayloadSkills

    if (-not (Get-Command bzr -ErrorAction SilentlyContinue)) {
        Write-Warning 'bzr not found on PATH; install it from https://github.com/randomparity/bzr'
    }

    foreach ($dest in $Dests) {
        Assert-NoSymlinkPath $dest

        if ($DryRun) {
            Write-Output "plan: install into $dest"
            $skills | ForEach-Object { Write-Output "  - $_" }
            continue
        }

        $destPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($dest)
        [void][IO.Directory]::CreateDirectory($destPath)
        if ($PSVersionTable.PSEdition -eq 'Core' -and $IsMacOS) {
            $permissionsVerified = Test-MacStagingPermissions $destPath
            if (-not $permissionsVerified) {
                [Console]::Error.WriteLine(
                    "warning: other principals can modify skills installed at '$destPath'; " +
                    'destination permissions are shared or could not be verified')
            }
        }

        Invoke-WithDestinationLock $destPath {
            foreach ($s in $skills) {
                if (Install-Skill $s $dest) {
                    Write-Output "install: ok   $s -> $dest"
                } else {
                    Write-Output "install: failed $s -> $dest"
                    $script:Failed = $true
                }
            }
        }
    }
}

# Detach and remove one owned skill directory; record a failure when anything is retained.
function Remove-OwnedSkill {
    param([string]$Dest, [string]$Skill)
    $destPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Dest)
    $target = Join-Path $destPath $Skill
    $reason = Get-MountBoundaryReason $target
    if ($reason) {
        [Console]::Error.WriteLine("uninstall: REFUSE ${target}: cannot establish mount-free ownership: $reason")
        $script:Failed = $true
        return
    }
    $aside = Join-Path $destPath ".bzr-skill.rm.$Skill.$PID"
    try {
        [IO.Directory]::Move($target, $aside)
    } catch {
        [Console]::Error.WriteLine("uninstall: ERROR moving ${target}: $_")
        $script:Failed = $true
        return
    }
    $reason = Get-MountBoundaryReason $aside
    if ($reason) {
        [Console]::Error.WriteLine("uninstall: ERROR retained ${aside}: $reason; unmount or move it, then remove the directory")
        $script:Failed = $true
        return
    }
    try {
        Remove-ReplacementTree $aside
    } catch {
        [Console]::Error.WriteLine("uninstall: ERROR retained ${aside}: $_; remove the directory")
        $script:Failed = $true
        return
    }
    Write-Output "uninstall: removed $target"
}

function Invoke-Uninstall {
    param([string[]]$Dests)

    foreach ($dest in $Dests) {
        Assert-NoSymlinkPath $dest

        if (-not (Test-Path -LiteralPath $dest -PathType Container)) { continue }
        $destPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($dest)
        Invoke-WithDestinationLock $destPath {
            foreach ($s in Get-DiscoveredSkills $dest) {
                Remove-OwnedSkill $dest $s
            }
        }
    }
}

function Get-SentinelVersion {
    param([string]$Folder)
    $sentinelPath = Join-Path $Folder $Sentinel
    if (-not (Test-Path $sentinelPath)) { return '' }
    $match = Select-String -Path $sentinelPath -Pattern '^source-version:\s*(.+)$'
    if ($match) { return $match.Matches[0].Groups[1].Value.Trim() }
    return ''
}

function Invoke-List {
    param([string[]]$Dests)

    $cur = Get-SourceVersion

    foreach ($dest in $Dests) {
        Assert-NoSymlinkPath $dest
        Write-Output "destination: $dest"

        $names = @(Get-DiscoveredSkills $dest)
        if ($names.Count -eq 0) { Write-Output '  (no bzr-managed skills)' }
        foreach ($s in $names) {
            $iv = Get-SentinelVersion (Join-Path $dest $s)
            if ($iv -eq $cur) {
                Write-Output ("  {0,-18} present ({1})" -f $s, $iv)
            } elseif (-not $SkillsSrc -or -not (Test-Path -LiteralPath $SkillsSrc -PathType Container)) {
                Write-Output ("  {0,-18} present (installed {1})" -f $s, $iv)
            } elseif (Test-Path -LiteralPath (Join-Path $SkillsSrc $s) -PathType Container) {
                Write-Output ("  {0,-18} present, stale (installed {1}, source {2}) -- re-run install.ps1" -f $s, $iv, $cur)
            } else {
                Write-Output ("  {0,-18} present (installed {1}, not in this payload)" -f $s, $iv)
            }
        }
    }
}

# Entry point
if ($Help -or (-not $Agent -and -not $List)) {
    Show-Usage
    return
}

$targets = if ($List -and -not $Agent) {
    Get-Destinations 'all'
} else {
    Get-Destinations $Agent
}

if ($Uninstall) {
    Invoke-Uninstall $targets
} elseif ($List) {
    Invoke-List $targets
} else {
    try {
        Resolve-SkillsSrc
        Invoke-Install $targets
    } finally {
        if ($script:TmpFetchDir -and (Test-Path $script:TmpFetchDir)) {
            Remove-Item $script:TmpFetchDir -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

if ($script:Failed) { exit 1 }
