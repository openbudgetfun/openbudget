# Prints the path of the newest signtool.exe that the Windows SDK installed.
$found = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $found) { throw 'signtool is not installed' }
$found.FullName
