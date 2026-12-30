# The Windows half of check-install.sh. GitHub's own account is an
# administrator, so this makes a normal one and does everything as that person:
# starts the app from the .zip, then installs, uses and uninstalls it.
# With SIGNER set, every program must be signed in that name.
param([string]$Files, [string]$Name, [string]$Out, [switch]$Inside)
$ErrorActionPreference = 'Stop'
$version = $Name -replace '^.*-v', ''

if (-not $Inside) {
    $shared = Join-Path $env:PUBLIC 'openbudget-check'
    New-Item -ItemType Directory $shared | Out-Null
    Copy-Item "$Files/$Name.*", "$PSScriptRoot/*.ps1" $shared
    $person = 'openbudget-person'
    $password = ConvertTo-SecureString "aA1!$([guid]::NewGuid())" -AsPlainText -Force
    New-LocalUser $person -Password $password | Out-Null
    Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $person
    icacls $shared /grant "${person}:(OI)(CI)M" | Out-Null

    $process = Start-Process pwsh -PassThru -LoadUserProfile -WorkingDirectory $shared `
        -Credential ([pscredential]::new($person, $password)) -ArgumentList @(
            '-NoProfile', '-File', "$shared\check-install.ps1", '-Inside',
            '-Files', $shared, '-Name', $Name, '-Out', "$shared\out")
    $null = $process.Handle
    $ended = $process.WaitForExit(600000)
    if (-not $ended) { $process.Kill($true) }
    Get-Content "$shared\out\install.log" -ErrorAction Continue
    Copy-Item "$shared\out\*" $Out -Recurse -Force
    if (-not $ended) { throw 'the check took more than 10 minutes' }
    exit $process.ExitCode
}

function Assert([string]$what, $actual, $expected) {
    Write-Host "${what}: $actual"
    if ($actual -ne $expected) { throw "$what is '$actual', not '$expected'" }
}
# Windows opens a console window behind a program whose header asks for one.
function Get-Subsystem([string]$program) {
    $bytes = [IO.File]::ReadAllBytes($program)
    $header = [BitConverter]::ToInt32($bytes, 0x3C)
    switch ([BitConverter]::ToUInt16($bytes, $header + 0x5C)) { 2 { 'window' } 3 { 'console' } }
}
function Assert-Signed([string[]]$programs) {
    if ($env:SIGNER) { & "$PSScriptRoot\check-signatures.ps1" -Signer $env:SIGNER -Files $programs }
}
# Everything under this account that OpenBudget or its app kit is named in.
function Get-Traces {
    $named = 'openbudget|leptoskit'
    Get-ChildItem $env:USERPROFILE -Recurse -Force -ErrorAction SilentlyContinue |
        Where-Object Name -Match $named | ForEach-Object FullName
    Get-ChildItem HKCU:\Software -Recurse -ErrorAction SilentlyContinue |
        Where-Object PSChildName -Match $named | ForEach-Object Name
}

New-Item -ItemType Directory $Out -Force | Out-Null
Start-Transcript "$Out\install.log" | Out-Null
try {
    # The environment is still that of the account that started this, and
    # Windows builds the names of a person's folders from it. So start from
    # where Windows itself recorded this account's profile.
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $env:USERPROFILE = Get-ItemPropertyValue ProfileImagePath `
        -Path "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\$($identity.User)"
    $env:APPDATA = "$env:USERPROFILE\AppData\Roaming"
    $env:LOCALAPPDATA = "$env:USERPROFILE\AppData\Local"
    $env:TEMP = $env:TMP = "$env:LOCALAPPDATA\Temp"
    $administrator = ([Security.Principal.WindowsPrincipal]$identity).IsInRole(
        [Security.Principal.WindowsBuiltInRole]::Administrator)
    Assert 'Is an administrator' $administrator $false

    $unpacked = "$env:USERPROFILE\unpacked"
    Expand-Archive "$Files\$Name.zip" $unpacked
    Assert-Signed "$Files\$Name.exe", "$unpacked\OpenBudgetApp.exe", "$unpacked\openbudget.exe"
    Assert 'The unpacked command' (& "$unpacked\openbudget.exe" --version) "openbudget $version"
    Assert 'The app opens a' (Get-Subsystem "$unpacked\OpenBudgetApp.exe") 'window'
    & "$PSScriptRoot\check-windows.ps1" -App "$unpacked\OpenBudgetApp.exe" -Out "$Out\unpacked"

    $install = Start-Process "$Files\$Name.exe" -Wait -PassThru -ArgumentList @(
        '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=`"$Out\setup.log`"")
    Assert 'The installer ended with' $install.ExitCode 0
    $app = "$env:LOCALAPPDATA\Programs\OpenBudget"
    Assert-Signed "$app\OpenBudgetApp.exe", "$app\openbudget.exe", "$app\unins000.exe"
    $entry = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\com.openbudget.app_is1'
    Assert 'Installed as' $entry.DisplayName 'OpenBudget'
    Assert "The app's version" $entry.DisplayVersion $version
    $menu = "$([Environment]::GetFolderPath('Programs'))\OpenBudget.lnk"
    $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($menu)
    Assert 'The Start menu opens' $shortcut.TargetPath "$app\OpenBudgetApp.exe"
    Assert 'The command' (& "$app\openbudget.exe" --version) "openbudget $version"
    & "$PSScriptRoot\check-windows.ps1" -App $shortcut.TargetPath -Out $Out

    # As the line in the app does, between two entries of the person's own.
    Set-ItemProperty HKCU:\Environment Path "%USERPROFILE%\first;$app;C:\last" -Type ExpandString

    # The check never signs in, so stand in for what a sign-in keeps.
    $signIn = 'entries.leptoskit.secure-store-v2:com.openbudget.app'
    cmdkey "/generic:$signIn" /user:entries /pass:none | Out-Null
    Assert 'Kept sign-ins' (cmdkey /list | Select-String $signIn -SimpleMatch).Count 1

    $uninstall = Start-Process "$app\unins000.exe" -Wait -PassThru -ArgumentList @(
        '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART')
    Assert 'The uninstaller ended with' $uninstall.ExitCode 0
    # It finishes in a copy of itself, so that it can delete the original.
    for ($i = 0; (Test-Path $app) -and $i -lt 60; $i++) { Start-Sleep 1 }
    Assert 'Path afterwards' `
        (Get-Item HKCU:\Environment).GetValue('Path', '', 'DoNotExpandEnvironmentNames') '%USERPROFILE%\first;C:\last'
    Assert 'Kept sign-ins' (cmdkey /list | Select-String $signIn -SimpleMatch).Count 0
    Remove-Item $unpacked -Recurse
    $left = @(Get-Traces)
    $left | ForEach-Object { Write-Host "Left behind: $_" }
    Assert 'Left behind' $left.Count 0
} catch {
    $_ | Format-List * -Force | Out-String | Write-Host
    exit 1
} finally {
    Stop-Transcript | Out-Null
}
