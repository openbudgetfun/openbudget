# The Windows half of check-install.sh. GitHub's own account is an
# administrator, so this makes a normal one and does everything as that person:
# starts the app from the .zip, then installs, uses and uninstalls it.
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
    # The environment can still be that of the account that started this.
    $env:USERPROFILE = [Environment]::GetFolderPath('UserProfile')
    $env:LOCALAPPDATA = [Environment]::GetFolderPath('LocalApplicationData')
    $env:APPDATA = [Environment]::GetFolderPath('ApplicationData')
    $env:TEMP = $env:TMP = "$env:LOCALAPPDATA\Temp"
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $administrator = ([Security.Principal.WindowsPrincipal]$identity).IsInRole(
        [Security.Principal.WindowsBuiltInRole]::Administrator)
    Assert 'Is an administrator' $administrator $false

    $unpacked = "$env:USERPROFILE\unpacked"
    Expand-Archive "$Files\$Name.zip" $unpacked
    Assert 'The unpacked command' (& "$unpacked\openbudget.exe" --version) "openbudget $version"
    & "$PSScriptRoot\check-windows.ps1" -App "$unpacked\OpenBudgetApp.exe" -Out "$Out\unpacked"

    $install = Start-Process "$Files\$Name.exe" -Wait -PassThru -ArgumentList @(
        '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=`"$Out\setup.log`"")
    Assert 'The installer ended with' $install.ExitCode 0
    $app = "$env:LOCALAPPDATA\Programs\OpenBudget"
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

    $uninstall = Start-Process "$app\unins000.exe" -Wait -PassThru -ArgumentList @(
        '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART')
    Assert 'The uninstaller ended with' $uninstall.ExitCode 0
    # It finishes in a copy of itself, so that it can delete the original.
    for ($i = 0; (Test-Path $app) -and $i -lt 60; $i++) { Start-Sleep 1 }
    Assert 'Path afterwards' `
        (Get-Item HKCU:\Environment).GetValue('Path', '', 'DoNotExpandEnvironmentNames') '%USERPROFILE%\first;C:\last'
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
