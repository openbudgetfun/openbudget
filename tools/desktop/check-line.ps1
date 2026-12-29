# The Windows half of check-line.sh: pastes $env:PASTED twice, then checks the
# person's own Path and starts the command as a new terminal would.
$ErrorActionPreference = "Stop"

$key = "HKCU:\Environment"
$kept = "%USERPROFILE%\kept"
$before = (Get-Item $key).GetValue("Path", "", "DoNotExpandEnvironmentNames")
Set-ItemProperty $key Path "$kept;$before" -Type ExpandString

Invoke-Expression $env:PASTED
Invoke-Expression $env:PASTED

$raw = (Get-Item $key).GetValue("Path", "", "DoNotExpandEnvironmentNames")
$entries = $raw -split ";"
if ($entries[0] -ne $kept) { throw "the line changed an entry it did not add: $($entries[0])" }
if (@($entries -eq $env:FOLDER).Count -ne 1) { throw "the folder is not there exactly once: $raw" }
if ((Get-Item $key).GetValueKind("Path") -ne "ExpandString") { throw "Path no longer expands" }

$env:Path = [Environment]::GetEnvironmentVariable("Path", "Machine") + ";" +
	[Environment]::GetEnvironmentVariable("Path", "User")
openbudget --version
