# Fixture for the native Windows installers. Emit content and DACLs for comparison
# after the same tree is restored or retained under its backup name.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Root, [switch]$Prepare)

$ErrorActionPreference = 'Stop'
$directory = Join-Path $Root 'original-directory'
$file = Join-Path $directory 'original-file'
if ($Prepare) {
    [void][IO.Directory]::CreateDirectory($directory)
    [IO.File]::WriteAllText($file, 'original nested bytes')
    $acl = Get-Acl -LiteralPath $directory
    $acl.SetAccessRuleProtection($true, $true)
    $guests = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-546')
    $rule = [Security.AccessControl.FileSystemAccessRule]::new(
        $guests, 'ReadAndExecute', 'ContainerInherit, ObjectInherit', 'None', 'Allow')
    $acl.AddAccessRule($rule)
    Set-Acl -LiteralPath $directory -AclObject $acl
}
foreach ($path in $Root, $directory, $file) {
    (Get-Acl -LiteralPath $path).GetSecurityDescriptorSddlForm(
        [Security.AccessControl.AccessControlSections]::Access)
}
[IO.File]::ReadAllText($file)
