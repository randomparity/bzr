#Requires -Version 5
[CmdletBinding()]
param([Parameter(Mandatory)][string]$BzrBin, [string]$ShellPath = (Get-Command pwsh).Source)

$ErrorActionPreference = 'Stop'
# The assertions below check native exit codes, including expected failures.
$PSNativeCommandUseErrorActionPreference = $false
$installer = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../install.ps1')).Path
$bzr = (Get-Item -LiteralPath $BzrBin).FullName
$pwsh = $ShellPath
$skill = 'bzr-reference'
$sentinel = '.bzr-skill-managed'
$repo = Split-Path -Parent (Split-Path -Parent $installer)
$nested = 'reference/commands.md'
$payload = Join-Path (Join-Path $repo 'content/skills/bzr-reference') $nested

function Assert-Equal {
    param($Actual, $Expected, [string]$Label)
    if ($Actual -cne $Expected) { throw "${Label}: expected '$Expected', got '$Actual'" }
}

function Assert-Contains {
    param([string]$Text, [string]$Part)
    if (-not $Text.Contains($Part)) { throw "missing '$Part' in '$Text'" }
}

function Invoke-CheckedProcess {
    param([string]$Executable, [string[]]$Arguments, [int]$Expected)
    $stdout = Join-Path $testRoot 'stdout'
    $stderr = Join-Path $testRoot 'stderr'
    & $Executable @Arguments > $stdout 2> $stderr
    $rc = $LASTEXITCODE
    $script:output = [IO.File]::ReadAllText($stdout)
    $script:diagnostic = [IO.File]::ReadAllText($stderr)
    Assert-Equal $rc $Expected "$Executable $Arguments ($output $diagnostic)"
}

function Invoke-Standalone {
    param([string]$Script, [int]$Expected, [switch]$Force)
    $arguments = @('-NoProfile', '-NonInteractive', '-File', $Script, '-Agent', 'standard')
    if ($Force) { $arguments += '-Force' }
    Invoke-CheckedProcess $pwsh $arguments $Expected
}

function Assert-Payload {
    Assert-Equal (Test-Path -LiteralPath (Join-Path $target 'obsolete')) $false 'obsolete file'
    $actual = (Get-FileHash -LiteralPath (Join-Path $target $nested)).Hash
    Assert-Equal $actual (Get-FileHash -LiteralPath $payload).Hash 'nested payload bytes'
    $ownership = [IO.File]::ReadAllText((Join-Path $target $sentinel))
    foreach ($field in 'managed-by: bzr-skill', "installed-skill: $skill",
            'source-version: ', 'source-commit: ') {
        Assert-Contains $ownership $field
    }
}

function Set-StalePayload {
    [IO.File]::WriteAllText((Join-Path $target 'obsolete'), 'old tree')
    [IO.File]::WriteAllText((Join-Path $target $nested), 'stale bytes')
}

function Assert-InstalledInheritance {
    if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) { return }
    $file = Join-Path $target $nested
    foreach ($path in $target, (Split-Path -Parent $file), $file) {
        $acl = Get-Acl -LiteralPath $path
        $sidType = [Security.Principal.SecurityIdentifier]
        $inherited = $acl.GetAccessRules($false, $true, $sidType)
        $matching = @($inherited | Where-Object {
            $_.IdentityReference -eq $grant.IdentityReference -and
            $_.FileSystemRights -eq $grant.FileSystemRights -and
            $_.AccessControlType -eq $grant.AccessControlType -and
            $_.PropagationFlags -eq 'None'
        })
        Assert-Equal ($matching.Count -gt 0) $true "inherited destination read grant on '$path'"
        Assert-Equal $acl.AreAccessRulesProtected $false "inheritance enabled on '$path'"
        Assert-Equal $acl.GetAccessRules($true, $false, $sidType).Count 0 "explicit grants on '$path'"
    }
}

function Test-NativeReplacement {
    $project = (New-Item -ItemType Directory -Path (Join-Path $testRoot 'project space')).FullName
    $env:BZR_SKILL_DEST_ROOT = $project
    $dest = Join-Path $project '.agents/skills'
    $target = Join-Path $dest $skill
    $installArgs = @('skills', 'install', '--agent', 'standard', '--project', $project)

    $windows = [Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT
    if ($windows) {
        [void][IO.Directory]::CreateDirectory($dest)
        $guests = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-546')
        $grant = [Security.AccessControl.FileSystemAccessRule]::new(
            $guests, 'ReadAndExecute', 'ContainerInherit, ObjectInherit', 'None', 'Allow')
        $acl = Get-Acl -LiteralPath $dest
        $acl.AddAccessRule($grant)
        Set-Acl -LiteralPath $dest -AclObject $acl
        # Check the destination policy on ordinary objects before either installer runs.
        [void][IO.Directory]::CreateDirectory((Split-Path -Parent (Join-Path $target $nested)))
        [IO.File]::WriteAllText((Join-Path $target $nested), 'control')
        Assert-InstalledInheritance
        [IO.Directory]::Delete($target, $true)
    }
    Invoke-Standalone $installer 0
    Assert-InstalledInheritance
    Set-StalePayload
    Invoke-CheckedProcess $bzr $installArgs 0
    Assert-Payload
    Assert-InstalledInheritance
    Set-StalePayload
    Invoke-Standalone $installer 0
    Assert-Payload
    Assert-InstalledInheritance
    Assert-Equal @(Get-ChildItem -Force -LiteralPath $dest -Filter '.bzr-skill.*').Count 0 'cleanup'

    [IO.Directory]::Delete($target, $true)
    [IO.File]::WriteAllText($target, 'foreign file')
    Invoke-Standalone $installer 1 -Force
    Assert-Equal ([IO.File]::ReadAllText($target)) 'foreign file' 'force preserves regular file'
    [IO.File]::Delete($target)
    [void][IO.Directory]::CreateDirectory($target)
    [IO.File]::WriteAllText((Join-Path $target 'obsolete'), 'foreign folder')
    [void][IO.Directory]::CreateDirectory((Join-Path $target $sentinel))
    Invoke-Standalone $installer 1
    Assert-Equal ([IO.File]::ReadAllText((Join-Path $target 'obsolete'))) 'foreign folder' 'marker directory grants no ownership'
    Invoke-Standalone $installer 0 -Force
    Assert-Payload

    $outside = Join-Path $testRoot 'outside'
    [IO.Directory]::Move($target, $outside)
    $linkType = if ($env:OS -eq 'Windows_NT') { 'Junction' } else { 'SymbolicLink' }
    New-Item -ItemType $linkType -Path $target -Target $outside | Out-Null
    try {
        Invoke-Standalone $installer 1 -Force
        Assert-Contains $diagnostic 'reparse-point'
        Invoke-CheckedProcess $bzr $installArgs 10
        Assert-Equal ([bool]([IO.File]::GetAttributes($target) -band
                    [IO.FileAttributes]::ReparsePoint)) $true "$linkType retained"
        Assert-Payload
    } finally {
        [IO.Directory]::Delete($target)
    }
    # A dangling junction still occupies the target name.
    $backing = [IO.Directory]::CreateDirectory((Join-Path $testRoot 'backing')).FullName
    New-Item -ItemType $linkType -Path $target -Target $backing | Out-Null
    try {
        [IO.Directory]::Delete($backing)
        Invoke-Standalone $installer 1 -Force
        Assert-Contains $diagnostic 'reparse-point'
        Assert-Equal ([bool]([IO.File]::GetAttributes($target) -band
                    [IO.FileAttributes]::ReparsePoint)) $true "dangling $linkType retained"
    } finally {
        # Recreate the backing directory so the directory-link type resolves on Unix too.
        [void][IO.Directory]::CreateDirectory($backing)
        [IO.Directory]::Delete($target)
    }

    [void][IO.Directory]::CreateDirectory($target)
    $nestedLink = Join-Path $target 'nested-link'
    [IO.File]::WriteAllText((Join-Path $outside 'keep'), 'outside bytes')
    New-Item -ItemType $linkType -Path $nestedLink -Target $outside | Out-Null
    if ($windows) {
        # A directory reparse point may be a mounted volume, so cleanup refuses it (ADR 0149).
        Invoke-Standalone $installer 1 -Force
        Assert-Contains $diagnostic "'$nestedLink' is on another mount"
        [IO.Directory]::Delete($nestedLink)
        Invoke-Standalone $installer 0 -Force
        New-Item -ItemType $linkType -Path $nestedLink -Target $outside | Out-Null
        Invoke-CheckedProcess $bzr $installArgs 10
        Assert-Contains $diagnostic 'mount-free ownership'
        $uninstallArgs = @('-NoProfile', '-NonInteractive', '-File', $installer, '-Agent',
            'standard', '-Uninstall')
        Invoke-CheckedProcess $pwsh $uninstallArgs 1
        Assert-Contains $diagnostic 'uninstall: REFUSE'
        Assert-Equal ([IO.File]::ReadAllText((Join-Path $nestedLink 'keep'))) 'outside bytes' 'junction kept'
        [IO.Directory]::Delete($nestedLink)
    } else {
        Invoke-Standalone $installer 0 -Force
    }
    Assert-Payload
    Assert-Equal ([IO.File]::ReadAllText((Join-Path $outside 'keep'))) 'outside bytes' 'nested link'

}

# Inject faults into native primitives in a private copy, keeping the published
# entry point, operation adapter and generated lookup in the execution path.
$faultStubs = {
    $script:SourceCommitOverride = 'fixture'
    $realMove = ${function:Move-ReplacementEntry}
    $realRead = ${function:Get-EntryAttributes}
    $realInheritance = ${function:Set-InstalledInheritance}
    $realRemove = ${function:Remove-ReplacementTree}
    $realOperation = ${function:Invoke-ReplacementOperation}
    $realBoundary = ${function:Find-MountBoundary}

    function Find-MountBoundary {
        param($Path)
        if (($fault -eq 'mount-inspect' -and $State -eq 'inspect') -or
            ($fault -eq 'mount-discard' -and $State -eq 'discard_aside')) {
            return (Join-Path $Path 'mounted')
        }
        if (($fault -eq 'mount-error' -and $State -eq 'inspect') -or
            ($fault -eq 'mount-discard-error' -and $State -eq 'discard_aside')) {
            throw 'injected mount check error'
        }
        & $realBoundary $Path
    }

    function Invoke-ReplacementOperation {
        param($Context, $State)
        [IO.File]::AppendAllText((Join-Path $DestRoot 'operations'), "$State`n")
        if (($State -eq 'restore' -and $fault -eq 'blocked') -or
            ($State -eq 'activate_new' -and $fault -eq 'activate_new-occupied')) {
            [void][IO.Directory]::CreateDirectory($Context.Target)
            [IO.File]::WriteAllText((Join-Path $Context.Target 'keep'), 'occupant')
        }
        if ($State -eq 'recheck') {
            switch ($fault) {
                'malformed' { [IO.File]::WriteAllText((Join-Path $Context.Aside $Sentinel), 'bad') }
                'foreign' { [IO.File]::Delete((Join-Path $Context.Aside $Sentinel)) }
                'missing' {
                    [IO.Directory]::Move($Context.Aside, (Join-Path $DestRoot 'relocated'))
                }
                'recheck-file' {
                    [IO.Directory]::Move($Context.Aside, (Join-Path $DestRoot 'relocated'))
                    [IO.File]::WriteAllText($Context.Aside, 'foreign file')
                }
                'recheck-link' {
                    [IO.Directory]::Move($Context.Aside, (Join-Path $DestRoot 'relocated'))
                    $backing = [IO.Directory]::CreateDirectory((Join-Path $DestRoot 'backing'))
                    $link = if ($env:OS -eq 'Windows_NT') { 'Junction' } else { 'SymbolicLink' }
                    New-Item -ItemType $link -Path $Context.Aside -Target $backing.FullName | Out-Null
                    [IO.Directory]::Delete($backing.FullName)
                }
                'unexpected' { return 'unrecognized' }
            }
        }
        if ($fault -eq "$State-read" -or ($fault -eq 'force-read' -and $State -eq 'inspect')) {
            $folder = if ($State -eq 'inspect') { $Context.Target } else { $Context.Aside }
            $lock = [IO.File]::Open((Join-Path $folder $Sentinel), 'Open', 'Read', 'None')
            try { & $realOperation $Context $State }
            finally { $lock.Dispose() }
            return
        }
        & $realOperation $Context $State
    }
    function Get-EntryAttributes {
        param($Path)
        if (($fault -eq 'inspect-error' -and $State -eq 'inspect') -or
            ($fault -eq 'recheck-error' -and $State -eq 'recheck')) {
            throw [UnauthorizedAccessException]::new("injected metadata error for '$Path'")
        }
        if ($fault -eq 'uninspectable' -and $State -in 'recheck', 'preserve' -and
            $Path -eq $Context.Aside) { throw 'injected persistent metadata error' }
        & $realRead $Path
    }
    function Move-ReplacementEntry {
        param($From, $To, $Attributes)
        if ($fault -eq "$State-failed" -or ($State -eq 'activate_existing' -and
                $fault -in 'blocked', 'restore-failed', 'restore-unknown', 'cleanup',
                'clean_stage-unknown')) {
            throw "injected $State failure"
        }
        & $realMove $From $To $Attributes
        if ($fault -eq "$State-unknown") { throw "injected $State lost acknowledgement" }
    }
    function Set-InstalledInheritance {
        param($Path)
        if ($fault -like 'inherit_*') { throw 'injected permission adjustment failure' }
        & $realInheritance $Path
    }
    function Remove-ReplacementTree {
        param($Path)
        if (($fault -eq 'cleanup' -and $State -eq 'clean_stage') -or
            ($fault -in 'discard', 'inherit_both' -and $State -eq 'discard_aside')) {
            throw "injected cleanup failure"
        }
        & $realRemove $Path
        if ($fault -eq "$State-unknown") { throw "injected $State lost acknowledgement" }
    }
}

function Test-Staging {
    param([string]$FaultName, [string]$Message)
    $case = Join-Path $testRoot $FaultName
    $env:BZR_SKILL_DEST_ROOT = $case
    $dest = Join-Path $case '.agents/skills'
    $target = [IO.Directory]::CreateDirectory((Join-Path $dest $skill)).FullName
    [IO.File]::WriteAllText((Join-Path $target 'SKILL.md'), 'old')
    $stubs = {
        $script:SourceCommitOverride = 'fixture'
        $realReserve = ${function:New-ReplacementWorkspace}
        function New-ReplacementWorkspace {
            param($Path)
            if ($fault -eq 'collision' -and (Split-Path -Leaf $Path) -ne '.bzr-skill.lock') {
                [void][IO.Directory]::CreateDirectory($Path)
                [IO.File]::WriteAllText((Join-Path $Path 'keep'), 'other owner')
            }
            & $realReserve $Path
        }
        function Copy-Item {
            [CmdletBinding()]
            param($LiteralPath, $Destination, [switch]$Recurse, [switch]$Force)
            [void][IO.Directory]::CreateDirectory($Destination)
            [IO.File]::WriteAllText((Join-Path $Destination 'partial'), 'partial')
            if ($fault -eq 'partial-copy') {
                if ($env:OS -eq 'Windows_NT') {
                    $owner = [Security.Principal.WindowsIdentity]::GetCurrent().User
                    foreach ($path in $Destination, (Join-Path $Destination 'partial')) {
                        $acl = Get-Acl -LiteralPath $path
                        $rules = $acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])
                        if ($rules.Count -ne 1 -or $rules[0].IdentityReference -ne $owner -or
                            $rules[0].FileSystemRights -ne 'FullControl' -or -not $rules[0].IsInherited) {
                            throw "expected private staging permissions on '$path'"
                        }
                    }
                }
                throw 'injected copy failure'
            }
        }
    }
    $fixture = Join-Path $fixtureDir 'install.ps1'
    $body = "`$fault = '$FaultName'`n" + $stubs.ToString() + "`n# Entry point"
    [IO.File]::WriteAllText($fixture, $source.Replace('# Entry point', $body))
    Invoke-Standalone $fixture 1
    Assert-Contains $diagnostic $Message
    Assert-Tree $target old
    $scratch = @(Get-ChildItem -Force -LiteralPath $dest -Filter '.bzr-skill.*')
    if ($FaultName -eq 'collision') {
        Assert-Equal $scratch.Count 1 'foreign workspace retained'
        $foreign = $scratch[0].FullName
        Assert-Equal ([IO.File]::ReadAllText((Join-Path $foreign 'keep'))) 'other owner' 'collision'
        Assert-Equal @(Get-ChildItem -Force -LiteralPath $foreign).Count 1 'no copied bytes'
    } else {
        Assert-Equal $scratch.Count 0 "$FaultName removed partial copy"
    }
    Write-Output "ok - $FaultName"
}

function Assert-Tree {
    param([string]$Path, [string]$Kind)
    if ($Kind -eq 'absent') {
        Assert-Equal (Test-Path -LiteralPath $Path) $false "path '$Path'"
    } elseif ($Kind -eq 'link') {
        $attributes = [IO.File]::GetAttributes($Path)
        Assert-Equal ([bool]($attributes -band [IO.FileAttributes]::ReparsePoint)) $true 'link'
    } elseif ($Kind -eq 'file') {
        Assert-Equal ([IO.File]::ReadAllText($Path)) 'foreign file' 'restored file bytes'
    } elseif ($Kind -eq 'occupied') {
        Assert-Equal ([IO.File]::ReadAllText((Join-Path $Path 'keep'))) 'occupant' 'occupant bytes'
        Assert-Equal @(Get-ChildItem -Force -LiteralPath $Path).Count 1 'no nested move'
    } else {
        Assert-Equal ([IO.File]::ReadAllText((Join-Path $Path 'SKILL.md'))) $Kind "bytes at '$Path'"
    }
}

function Test-Fault {
    param($FaultName, $LastOp, $TargetTree, $StageTree, $AsideTree, $Message)
    $case = (New-Item -ItemType Directory -Path (Join-Path $testRoot $FaultName)).FullName
    $env:BZR_SKILL_DEST_ROOT = $case
    $dest = Join-Path $case '.agents/skills'
    $target = Join-Path $dest $skill
    if ($FaultName -notlike 'activate_new-*' -and $FaultName -ne 'inherit_new') {
        [void][IO.Directory]::CreateDirectory($target)
        [IO.File]::WriteAllText((Join-Path $target 'SKILL.md'), 'old')
        $valid = Join-Path $PSScriptRoot 'fixtures/sentinels/valid/bzr-reference'
        [IO.File]::Copy($valid, (Join-Path $target $sentinel))
    }
    $aclFixture = Join-Path $PSScriptRoot 'original-permissions.ps1'
    $checkOriginal = $env:OS -eq 'Windows_NT' -and $FaultName -in 'activate_existing-failed', 'restore-failed'
    if ($checkOriginal) {
        $original = @(& $aclFixture -Root $target -Prepare) -join "`n"
    }
    $fixture = Join-Path $fixtureDir 'install.ps1'
    $body = "`$fault = '$FaultName'`n" + $faultStubs.ToString() + "`n# Entry point"
    [IO.File]::WriteAllText($fixture, $source.Replace('# Entry point', $body))
    $warning = $FaultName -like 'inherit_*' -or
        $FaultName -in 'discard', 'discard_aside-unknown', 'mount-discard', 'mount-discard-error'
    $success = $warning -or $FaultName -eq 'force-read'
    $exitCode = if ($success) { 0 } else { 1 }
    $force = $FaultName -in 'recheck-file', 'recheck-link', 'force-read'
    Invoke-Standalone $fixture $exitCode -Force:$force
    if ($FaultName -eq 'force-read') { Assert-Equal $diagnostic '' 'force skips marker read' }
    else { Assert-Contains $diagnostic $Message }
    Assert-Equal ($output.Contains("install: ok   $skill")) $success "$FaultName success stream"
    Assert-Equal ($output.Contains($Message)) $false "$FaultName diagnostic stream"
    if ($FaultName -like 'inherit_*') { Assert-Contains $diagnostic $target }
    if ($FaultName -eq 'inherit_both') { Assert-Contains $diagnostic 'injected cleanup failure' }
    $operations = [IO.File]::ReadAllLines((Join-Path $case 'operations'))
    Assert-Equal $operations[-1] $LastOp "$FaultName last operation"
    Assert-Tree $target $TargetTree
    $scratch = @(Get-ChildItem -Force -LiteralPath $dest -Filter '.bzr-skill.*')
    if ($StageTree -eq 'absent' -and $AsideTree -eq 'absent' -and
        $FaultName -notlike '*-unknown') {
        Assert-Equal $scratch.Count 0 "$FaultName workspace cleanup"
    } else {
        Assert-Equal $scratch.Count 1 "$FaultName retained workspace"
        $stage = Join-Path $scratch[0].FullName 'stage'
        $aside = Join-Path $scratch[0].FullName 'aside'
        Assert-Tree $stage $StageTree
        Assert-Tree $aside $AsideTree
        if ($warning) {
            Assert-Contains $diagnostic "install: WARNING"
            Assert-Contains $diagnostic $aside
        } elseif ($FaultName -eq 'cleanup') {
            Assert-Contains $diagnostic $stage
            Assert-Contains $diagnostic 'injected activate_existing failure'
        } else {
            foreach ($location in @(@($target, $TargetTree), @($stage, $StageTree),
                        @($aside, $AsideTree))) {
                $status = if ($location[1] -eq 'absent') { 'absent' } else { 'present' }
                if ($FaultName -eq 'uninspectable' -and $location[0] -eq $aside) {
                    $status = 'uninspectable'
                }
                Assert-Contains $diagnostic "'$($location[0])' $status"
            }
        }
    }
    if ($checkOriginal) {
        $location = if ($FaultName -eq 'restore-failed') { $aside } else { $target }
        $observed = @(& $aclFixture -Root $location) -join "`n"
        Assert-Equal $observed $original "$FaultName original DACLs and nested bytes"
    }
    if ($FaultName -in 'missing', 'recheck-file', 'recheck-link') {
        Assert-Tree (Join-Path $case 'relocated') old
    }
    if ($FaultName -eq 'recheck-link') {
        [void][IO.Directory]::CreateDirectory((Join-Path $case 'backing'))
        [IO.Directory]::Delete($target)
    }
    Write-Output "ok - $FaultName"
}

# Uninstall finds what this shell's standalone install wrote; Windows PowerShell 5.1
# writes its sentinel with a BOM and CRLF line endings (ADR 0154).
function Test-DiscoveredUninstall {
    $case = (New-Item -ItemType Directory -Path (Join-Path $testRoot 'discovered')).FullName
    $env:BZR_SKILL_DEST_ROOT = $case
    $target = Join-Path $case ".agents/skills/$skill"
    Invoke-Standalone $installer 0
    $uninstallArgs = @('-NoProfile', '-NonInteractive', '-File', $installer, '-Agent',
        'standard', '-Uninstall')
    Invoke-CheckedProcess $pwsh $uninstallArgs 0
    Assert-Contains $output "uninstall: removed $target"
    Assert-Equal (Test-Path -LiteralPath $target) $false 'discovered skill removed'

    # A BOM-less sentinel, as the binary and install.sh write it, is discovered too.
    [void][IO.Directory]::CreateDirectory($target)
    [IO.File]::WriteAllText((Join-Path $target 'SKILL.md'), 'other')
    $owned = "managed-by: bzr-skill`ninstalled-skill: $skill`nsource-version: 1`nsource-commit: x`n"
    [IO.File]::WriteAllText((Join-Path $target $sentinel), $owned, [Text.UTF8Encoding]::new($false))
    Invoke-CheckedProcess $pwsh $uninstallArgs 0
    Assert-Contains $output "uninstall: removed $target"
    Assert-Equal (Test-Path -LiteralPath $target) $false 'BOM-less discovered skill removed'
}

function Test-UninstallMount {
    param([string]$FaultName, [string]$Message)
    $case = (New-Item -ItemType Directory -Path (Join-Path $testRoot $FaultName)).FullName
    $env:BZR_SKILL_DEST_ROOT = $case
    $dest = Join-Path $case '.agents/skills'
    $target = Join-Path $dest $skill
    [void][IO.Directory]::CreateDirectory($target)
    [IO.File]::WriteAllText((Join-Path $target 'SKILL.md'), 'old')
    $owned = "managed-by: bzr-skill`ninstalled-skill: $skill`nsource-version: old`nsource-commit: old`n"
    [IO.File]::WriteAllText((Join-Path $target $sentinel), $owned)
    $stubs = {
        $realBoundary = ${function:Find-MountBoundary}
        $realRemove = ${function:Remove-ReplacementTree}
        function Find-MountBoundary {
            param($Path)
            $detached = (Split-Path -Leaf $Path).StartsWith('.bzr-skill.rm.')
            if (($fault -eq 'uninstall-target' -and -not $detached) -or
                ($fault -eq 'uninstall-aside' -and $detached)) {
                return (Join-Path $Path 'mounted')
            }
            if ($fault -eq 'uninstall-aside-error' -and $detached) {
                throw 'injected mount check error'
            }
            & $realBoundary $Path
        }
        function Remove-ReplacementTree {
            param($Path)
            if ($fault -eq 'uninstall-remove') { throw 'injected removal failure' }
            & $realRemove $Path
        }
    }
    $fixture = Join-Path $fixtureDir 'install.ps1'
    $body = "`$fault = '$FaultName'`n" + $stubs.ToString() + "`n# Entry point"
    [IO.File]::WriteAllText($fixture, $source.Replace('# Entry point', $body))
    $expected = if ($FaultName -eq 'uninstall-clean') { 0 } else { 1 }
    $arguments = @('-NoProfile', '-NonInteractive', '-File', $fixture, '-Agent', 'standard',
        '-Uninstall')
    Invoke-CheckedProcess $pwsh $arguments $expected
    Assert-Contains ($output + $diagnostic) $Message
    $detached = @(Get-ChildItem -Force -LiteralPath $dest -Filter '.bzr-skill.rm.*')
    if ($FaultName -eq 'uninstall-target') {
        Assert-Tree $target old
        Assert-Equal $detached.Count 0 "$FaultName moved nothing"
    } elseif ($FaultName -eq 'uninstall-clean') {
        Assert-Tree $target absent
        Assert-Equal $detached.Count 0 "$FaultName removed the detached copy"
    } else {
        Assert-Tree $target absent
        Assert-Equal $detached.Count 1 "$FaultName retained the detached copy"
        Assert-Tree $detached[0].FullName old
        Assert-Contains $diagnostic "uninstall: ERROR retained $($detached[0].FullName)"
        Assert-Equal $output.Contains('uninstall: removed') $false "$FaultName claims no removal"
    }
    Write-Output "ok - $FaultName"
}

$testRoot = (New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) (
            'bzr native replacement ' + [Guid]::NewGuid()))).FullName
$savedDest = $env:BZR_SKILL_DEST_ROOT
$savedArchive = $env:BZR_SKILL_TARBALL_URL
$savedRef = $env:BZR_SKILL_REF
try {
    $env:BZR_SKILL_TARBALL_URL = $null
    $env:BZR_SKILL_REF = $null
    & (Join-Path $PSScriptRoot 'destination-lock.ps1') -Root $testRoot -Binary $bzr -ShellPath $pwsh
    Test-NativeReplacement
    Write-Output 'ok - binary and standalone replacement, force policy and link refusal'
    Test-DiscoveredUninstall
    Write-Output 'ok - standalone uninstall discovers its own installation'

    $source = [IO.File]::ReadAllText($installer)
    $fixtureDir = (New-Item -ItemType Directory -Path (Join-Path $testRoot 'agent-skills')).FullName
    $inputSkill = [IO.Directory]::CreateDirectory((Join-Path $testRoot "content/skills/$skill"))
    [IO.File]::WriteAllText((Join-Path $inputSkill.FullName 'SKILL.md'), 'new')
    Test-Staging collision 'reserve'
    Test-Staging partial-copy 'injected copy failure'
    Test-Staging missing-entry 'regular SKILL.md'
    Test-Fault malformed clean_stage old absent absent 'foreign folder'
    Test-Fault inspect-read clean_stage old absent absent 'cannot read'
    Test-Fault recheck-read recheck absent new old 'cannot read'
    Test-Fault force-read discard_aside new absent absent 'cannot read'
    Test-Fault inspect-error clean_stage old absent absent 'injected metadata error'
    Test-Fault detach-failed clean_stage old absent absent 'injected detach failure'
    Test-Fault detach-unknown detach absent new old 'lost acknowledgement'
    Test-Fault recheck-error recheck absent new old 'injected metadata error'
    Test-Fault uninspectable recheck absent new old 'persistent metadata error'
    Test-Fault recheck-file clean_stage file absent absent 'non-directory'
    Test-Fault recheck-link clean_stage link absent absent 'symlink/reparse-point'
    Test-Fault missing recheck absent new absent 'detached entry missing'
    Test-Fault unexpected recheck absent new old 'unrecognized'
    Test-Fault foreign clean_stage old absent absent 'foreign folder'
    Test-Fault activate_new-occupied clean_stage occupied absent absent 'destination occupied'
    Test-Fault activate_new-failed clean_stage absent absent absent 'injected activate_new failure'
    Test-Fault activate_new-unknown activate_new new absent absent 'lost acknowledgement'
    Test-Fault activate_existing-failed clean_stage old absent absent 'activate_existing failure'
    Test-Fault activate_existing-unknown activate_existing new absent old 'lost acknowledgement'
    Test-Fault blocked restore occupied new old 'destination occupied'
    Test-Fault restore-failed restore absent new old 'injected restore failure'
    Test-Fault restore-unknown restore old new absent 'lost acknowledgement'
    Test-Fault cleanup clean_stage old new absent 'injected cleanup failure'
    Test-Fault inherit_new inherit_new new absent absent 'injected permission adjustment failure'
    Test-Fault inherit_old discard_aside new absent absent 'injected permission adjustment failure'
    Test-Fault inherit_both discard_aside new absent old 'injected permission adjustment failure'
    Test-Fault discard discard_aside new absent old 'injected cleanup failure'
    Test-Fault discard_aside-unknown discard_aside new absent absent 'lost acknowledgement'
    Test-Fault clean_stage-unknown clean_stage old absent absent 'lost acknowledgement'
    Test-Fault mount-inspect clean_stage old absent absent "mounted' is on another mount"
    Test-Fault mount-error clean_stage old absent absent 'injected mount check error'
    Test-Fault mount-discard discard_aside new absent old 'replacement committed; retained previous skill'
    Test-Fault mount-discard-error discard_aside new absent old 'injected mount check error'
    Test-UninstallMount uninstall-clean 'uninstall: removed'
    Test-UninstallMount uninstall-target 'uninstall: REFUSE'
    Test-UninstallMount uninstall-aside "mounted' is on another mount"
    Test-UninstallMount uninstall-aside-error 'injected mount check error'
    Test-UninstallMount uninstall-remove 'injected removal failure'
} finally {
    $env:BZR_SKILL_DEST_ROOT = $savedDest
    $env:BZR_SKILL_TARBALL_URL = $savedArchive
    $env:BZR_SKILL_REF = $savedRef
    [IO.Directory]::Delete($testRoot, $true)
}

# The final child process deliberately fails. The assertions above own the fixture result.
exit 0
