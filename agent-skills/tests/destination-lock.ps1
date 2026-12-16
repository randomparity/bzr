#Requires -Version 5
param([Parameter(Mandatory)][string]$Root,
    [Parameter(Mandatory)][string]$Binary, [Parameter(Mandatory)][string]$ShellPath)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$installer = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../install.ps1')).Path
$posix = Join-Path (Split-Path -Parent $installer) 'install.sh'
$Root = [IO.Directory]::CreateDirectory((Join-Path $Root ('locks-' + [Guid]::NewGuid()))).FullName
$project = Join-Path $Root 'lock project'
$env:BZR_SKILL_DEST_ROOT = $project
$dest = Join-Path $project '.agents/skills'
$lock = Join-Path $dest '.bzr-skill.lock'
$keep = Join-Path $lock 'keep'
$stderr = Join-Path $Root 'lock-error'
$standalone = @('-NoProfile', '-NonInteractive', '-File', $installer, '-Agent', 'standard')

function Assert-Blocked {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments > $null 2> $stderr
    $message = [IO.File]::ReadAllText($stderr)
    if ($LASTEXITCODE -eq 0 -or $message -notmatch 'destination (is )?lock') {
        throw "expected lock refusal from $Program $Arguments, got $LASTEXITCODE $message"
    }
    if ([IO.File]::ReadAllText($skillFile) -ne 'before') { throw 'skill changed during refusal' }
}

function Test-Contenders {
    Assert-Blocked $ShellPath ($standalone + '-Force')
    Assert-Blocked $ShellPath ($standalone + '-Uninstall')
    Assert-Blocked $Binary @('skills', 'install', '--agent', 'standard', '--project', $project)
    if ($env:OS -ne 'Windows_NT') { Assert-Blocked sh @($posix, '--agent', 'standard') }
    if (-not [IO.Directory]::Exists($lock)) { throw 'lost destination lock' }
    $probes.Add('blocked')
}

# A one-skill checkout. Start real contenders synchronously at each mutation boundary.
$fixture = Join-Path $Root 'agent-skills/install.ps1'
[void][IO.Directory]::CreateDirectory((Split-Path -Parent $fixture))
$inputDir = [IO.Directory]::CreateDirectory((Join-Path $Root 'content/skills/bzr-reference'))
[IO.File]::WriteAllText((Join-Path $inputDir.FullName 'SKILL.md'), 'test')
$managed = [IO.Directory]::CreateDirectory((Join-Path $dest 'bzr-reference'))
$skillFile = Join-Path $managed.FullName 'SKILL.md'
[IO.File]::WriteAllText($skillFile, 'before')
$stamp = Join-Path $managed.FullName '.bzr-skill-managed'
[IO.File]::WriteAllLines($stamp, [string[]]@(
    'managed-by: bzr-skill', 'installed-skill: bzr-reference',
    'source-version: old', 'source-commit: fixture'))
$source = [IO.File]::ReadAllText($installer)
$callbacks = {
    function Install-Skill {
        Test-Contenders
        return $true
    }
    function Get-DiscoveredSkills {
        Test-Contenders
        throw 'discovery failure'
    }
}
[IO.File]::WriteAllText($fixture, $source.Replace('# Entry point', $callbacks.ToString()))
$probes = [Collections.Generic.List[string]]::new()
& $fixture -Agent standard
if ([IO.Directory]::Exists($lock)) { throw 'leaked install lock' }
try {
    & $fixture -Agent standard -Uninstall
    throw 'expected discovery failure'
}
catch { if ($_.Exception.Message -ne 'discovery failure') { throw } }
if ($probes.Count -ne 2 -or [IO.Directory]::Exists($lock)) { throw 'uninstall cleanup' }

[void][IO.Directory]::CreateDirectory($lock)
$pidPath = Join-Path $lock 'pid'
[IO.File]::WriteAllText($pidPath, "$PID")
Assert-Blocked $ShellPath ($standalone + '-Force')
Assert-Blocked $ShellPath ($standalone + '-Uninstall')
if ([IO.File]::ReadAllText($pidPath) -ne "$PID") { throw 'peer lock altered' }
[IO.File]::Delete($pidPath)
[IO.Directory]::Delete($lock)

$callbacks = {
    function Install-Skill {
        [IO.File]::WriteAllText($keep, 'mine')
        return $true
    }
}
[IO.File]::WriteAllText($fixture, $source.Replace('# Entry point', $callbacks.ToString()))
try {
    & $fixture -Agent standard
    throw 'cleanup error ignored'
}
catch { if ($_.Exception.Message -notmatch 'release destination lock') { throw } }
if ([IO.File]::ReadAllText($keep) -ne 'mine') { throw 'foreign file changed' }
Write-Output 'ok - PowerShell destination lock'
