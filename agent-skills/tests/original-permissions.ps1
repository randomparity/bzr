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
# Named ACL providers reconstruct inherited flags relative to the current parent.
# Compare the stored descriptor as well as the permissions the provider reports.
if (-not ('OriginalFileSecurity' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Security.AccessControl;

public static class OriginalFileSecurity {
    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool GetFileSecurity(string path, uint info, byte[] buffer,
                                               uint length, out uint needed);

    public static string Dacl(string path) {
        const uint dacl = 4;
        uint needed;
        GetFileSecurity(path, dacl, null, 0, out needed);
        if (needed == 0) throw new Win32Exception();
        byte[] buffer = new byte[needed];
        if (!GetFileSecurity(path, dacl, buffer, needed, out needed)) throw new Win32Exception();
        return new RawSecurityDescriptor(buffer, 0).GetSddlForm(AccessControlSections.Access);
    }
}
'@
}
foreach ($path in $Root, $directory, $file) {
    [OriginalFileSecurity]::Dacl($path)
    $acl = Get-Acl -LiteralPath $path
    $acl.AreAccessRulesProtected
    foreach ($rule in $acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])) {
        $rule.IdentityReference.Value
        [int]$rule.FileSystemRights
        [int]$rule.AccessControlType
        [int]$rule.InheritanceFlags
        [int]$rule.PropagationFlags
    }
}
[IO.File]::ReadAllText($file)
