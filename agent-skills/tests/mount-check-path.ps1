# Run install.ps1's non-Windows mount check on a quoted path under legacy native argument
# passing, which drops embedded quotes from native arguments (ADR 0149).
param([Parameter(Mandatory)][string]$Installer, [Parameter(Mandatory)][string]$Root)

$ErrorActionPreference = 'Stop'
$ast = [Management.Automation.Language.Parser]::ParseFile($Installer, [ref]$null, [ref]$null)
$names = @('Find-MountBoundary', 'Get-MountBoundaryProgram')
foreach ($definition in $ast.FindAll({
            param($node)
            $node -is [Management.Automation.Language.FunctionDefinitionAst] -and
            $names -contains $node.Name
        }, $true)) {
    . ([scriptblock]::Create($definition.Extent.Text))
}
$PSNativeCommandArgumentPassing = 'Legacy'
$quoted = [IO.Directory]::CreateDirectory((Join-Path $Root 'quoted"skill dir')).FullName
[void][IO.Directory]::CreateDirectory((Join-Path $quoted 'nested'))
$found = Find-MountBoundary $quoted
if ($null -ne $found) { throw "mount check of '$quoted' reported '$found'" }
Write-Output 'mount check keeps a quoted path'
