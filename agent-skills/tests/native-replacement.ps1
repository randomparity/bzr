#Requires -Version 5
[CmdletBinding()]
param([Parameter(Mandatory)][string]$BzrBin)

$ErrorActionPreference = 'Stop'
# The assertions below check native exit codes, including expected failures.
$PSNativeCommandUseErrorActionPreference = $false
$installer = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../install.ps1')).Path
$bzr = (Get-Item -LiteralPath $BzrBin).FullName
$pwsh = (Get-Command pwsh -CommandType Application | Select-Object -First 1).Source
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

function Test-NativeReplacement {
    $project = (New-Item -ItemType Directory -Path (Join-Path $testRoot 'project space')).FullName
    $env:BZR_SKILL_DEST_ROOT = $project
    $dest = Join-Path $project '.agents/skills'
    $target = Join-Path $dest $skill
    $installArgs = @('skills', 'install', '--agent', 'standard', '--project', $project)

    Invoke-Standalone $installer 0
    Set-StalePayload
    Invoke-CheckedProcess $bzr $installArgs 0
    Assert-Payload
    Set-StalePayload
    Invoke-Standalone $installer 0
    Assert-Payload
    Assert-Equal @(Get-ChildItem -Force -LiteralPath $dest -Filter '.bzr-skill.*').Count 0 'cleanup'

    [IO.Directory]::Delete($target, $true)
    [IO.File]::WriteAllText($target, 'foreign file')
    Invoke-Standalone $installer 1 -Force
    Assert-Equal ([IO.File]::ReadAllText($target)) 'foreign file' 'force preserves regular file'
    [IO.File]::Delete($target)
    [void][IO.Directory]::CreateDirectory($target)
    [IO.File]::WriteAllText((Join-Path $target 'obsolete'), 'foreign folder')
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
    Invoke-Standalone $installer 0 -Force
    Assert-Payload
    Assert-Equal ([IO.File]::ReadAllText((Join-Path $outside 'keep'))) 'outside bytes' 'nested link'

}

# Inject faults into native primitives in a private copy, keeping the published
# entry point, operation adapter and generated lookup in the execution path.
$faultStubs = {
    $script:SourceCommitOverride = 'fixture'
    $SkillNames = @('bzr-reference')
    $realMove = ${function:Move-ReplacementEntry}
    $realRead = ${function:Get-EntryAttributes}
    $realRemove = ${function:Remove-ReplacementTree}
    $realOperation = ${function:Invoke-ReplacementOperation}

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
    function Remove-ReplacementTree {
        param($Path)
        if (($fault -eq 'cleanup' -and $State -eq 'clean_stage') -or
            ($fault -eq 'discard' -and $State -eq 'discard_aside')) {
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
        $SkillNames = @('bzr-reference')
        $script:SourceCommitOverride = 'fixture'
        function New-Item {
            [CmdletBinding()]
            param($Path, $ItemType)
            if ($fault -eq 'collision') {
                [void][IO.Directory]::CreateDirectory($Path)
                [IO.File]::WriteAllText((Join-Path $Path 'keep'), 'other owner')
            }
            Microsoft.PowerShell.Management\New-Item @PSBoundParameters
        }
        function Copy-Item {
            [CmdletBinding()]
            param($LiteralPath, $Destination, [switch]$Recurse, [switch]$Force)
            [void][IO.Directory]::CreateDirectory($Destination)
            [IO.File]::WriteAllText((Join-Path $Destination 'partial'), 'partial')
            if ($fault -eq 'partial-copy') { throw 'injected copy failure' }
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
    if ($FaultName -notlike 'activate_new-*') {
        [void][IO.Directory]::CreateDirectory($target)
        [IO.File]::WriteAllText((Join-Path $target 'SKILL.md'), 'old')
        [IO.File]::WriteAllText((Join-Path $target $sentinel), 'managed')
    }
    $fixture = Join-Path $fixtureDir 'install.ps1'
    $body = "`$fault = '$FaultName'`n" + $faultStubs.ToString() + "`n# Entry point"
    [IO.File]::WriteAllText($fixture, $source.Replace('# Entry point', $body))
    $warning = $FaultName -in 'discard', 'discard_aside-unknown'
    $exitCode = if ($warning) { 0 } else { 1 }
    Invoke-Standalone $fixture $exitCode -Force:($FaultName -in 'recheck-file', 'recheck-link')
    Assert-Contains $diagnostic $Message
    Assert-Equal ($output.Contains("install: ok   $skill")) $warning "$FaultName success stream"
    Assert-Equal ($output.Contains($Message)) $false "$FaultName diagnostic stream"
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
    if ($FaultName -in 'missing', 'recheck-file', 'recheck-link') {
        Assert-Tree (Join-Path $case 'relocated') old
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
    Test-NativeReplacement
    Write-Output 'ok - binary and standalone replacement, force policy and link refusal'

    $source = [IO.File]::ReadAllText($installer)
    $fixtureDir = (New-Item -ItemType Directory -Path (Join-Path $testRoot 'agent-skills')).FullName
    $inputSkill = [IO.Directory]::CreateDirectory((Join-Path $testRoot "content/skills/$skill"))
    [IO.File]::WriteAllText((Join-Path $inputSkill.FullName 'SKILL.md'), 'new')
    Test-Staging collision 'reserve'
    Test-Staging partial-copy 'injected copy failure'
    Test-Staging missing-entry 'regular SKILL.md'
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
    Test-Fault discard discard_aside new absent old 'WARNING'
    Test-Fault discard_aside-unknown discard_aside new absent absent 'lost acknowledgement'
    Test-Fault clean_stage-unknown clean_stage old absent absent 'lost acknowledgement'
} finally {
    $env:BZR_SKILL_DEST_ROOT = $savedDest
    $env:BZR_SKILL_TARBALL_URL = $savedArchive
    $env:BZR_SKILL_REF = $savedRef
    [IO.Directory]::Delete($testRoot, $true)
}
