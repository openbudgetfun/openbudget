# Starts the built Windows app and drives it to the sign-in screen through UI
# Automation, keeping a screenshot of each screen.
#
# usage: check-windows.ps1 -App <app folder> -Out <output folder>
param([string]$App, [string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type -Namespace Desktop -Name Native -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint x, uint y, uint data, UIntPtr extra);
'@
[Desktop.Native]::SetProcessDPIAware() | Out-Null

New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$clock = [Diagnostics.Stopwatch]::StartNew()
$process = Start-Process (Resolve-Path "$App/openbudget_kit.exe") -PassThru `
    -RedirectStandardOutput "$Out/app.log" -RedirectStandardError "$Out/app-error.log"
# Keeps the exit code readable once the process is gone.
$null = $process.Handle
$automation = [Windows.Automation.AutomationElement]
$everything = [Windows.Automation.Condition]::TrueCondition

function Get-Nodes {
    $process.Refresh()
    if ($process.MainWindowHandle -eq 0) { return @() }
    $window = $automation::FromHandle($process.MainWindowHandle)
    @($window) + @($window.FindAll([Windows.Automation.TreeScope]::Descendants, $everything))
}
function Get-Words($node) {
    try { "$($node.Current.Name) $($node.Current.HelpText)" } catch { '' }
}
function Find-Words([string]$text) {
    Get-Nodes | Where-Object { (Get-Words $_).Contains($text) } | Select-Object -First 1
}
function Save-Tree([string]$name) {
    Get-Nodes | ForEach-Object { "$($_.Current.ControlType.ProgrammaticName) [$($_.Current.ClassName)]: $(Get-Words $_)" } |
        Set-Content "$Out/$name.tree.txt"
}
function Save-Shot([string]$name, [switch]$Unchecked) {
    $screen = [Windows.Forms.SystemInformation]::VirtualScreen
    $image = New-Object Drawing.Bitmap $screen.Width, $screen.Height
    $canvas = [Drawing.Graphics]::FromImage($image)
    $canvas.CopyFromScreen($screen.Location, [Drawing.Point]::Empty, $screen.Size)
    $image.Save("$Out/$name.png", [Drawing.Imaging.ImageFormat]::Png)
    if ($Unchecked) { return }
    # A window that drew nothing is a title bar over one flat colour. Sample
    # inside the window only, so the desktop never counts.
    $area = $automation::FromHandle($process.MainWindowHandle).Current.BoundingRectangle
    $colours = New-Object 'Collections.Generic.HashSet[int]'
    for ($y = [int]$area.Top + 40; $y -lt [Math]::Min($area.Bottom, $screen.Height); $y += 3) {
        for ($x = [int]$area.Left + 8; $x -lt [Math]::Min($area.Right, $screen.Width); $x += 3) {
            [void]$colours.Add($image.GetPixel($x, $y).ToArgb())
        }
    }
    Write-Host "        $name.png has $($colours.Count) sampled colours"
    if ($colours.Count -lt 40) { throw "FAIL: $name.png looks blank" }
}
function Get-Light($colour) {
    $parts = $colour.R, $colour.G, $colour.B | ForEach-Object {
        $part = $_ / 255
        if ($part -le 0.04045) { $part / 12.92 } else { [Math]::Pow(($part + 0.055) / 1.055, 2.4) }
    }
    0.2126 * $parts[0] + 0.7152 * $parts[1] + 0.0722 * $parts[2]
}
# How much of the middle of a button stands out from what is directly behind
# it, the commonest colour there, by the 4.5 to 1 that WCAG asks of text. The
# part is small so that it never reaches past the edge of the label.
function Get-LabelShare($image, $area) {
    $left = [int]($area.X + $area.Width / 2) - 12
    $top = [int]($area.Y + $area.Height / 2) - 4
    $pixels = foreach ($y in $top..($top + 7)) {
        foreach ($x in $left..($left + 23)) { $image.GetPixel($x, $y) }
    }
    $groups = @($pixels | Group-Object { $_.ToArgb() } | Sort-Object Count -Descending)
    $behind = Get-Light $groups[0].Group[0]
    $stands = 0
    foreach ($group in $groups) {
        $light = Get-Light $group.Group[0]
        $ratio = ([Math]::Max($light, $behind) + 0.05) / ([Math]::Min($light, $behind) + 0.05)
        if ($ratio -ge 4.5) { $stands += $group.Count }
    }
    $stands / $pixels.Count
}
function Wait-For([string]$what, [scriptblock]$find, [int]$seconds = 60) {
    $deadline = $clock.Elapsed.TotalSeconds + $seconds
    while ($clock.Elapsed.TotalSeconds -lt $deadline) {
        if ($process.HasExited) { throw "FAIL: the app exited with $($process.ExitCode)" }
        $found = & $find
        if ($found) {
            Write-Host ('{0,6:N1}s {1}' -f $clock.Elapsed.TotalSeconds, $what)
            return $found
        }
        Start-Sleep -Milliseconds 500
    }
    Save-Shot 'failure' -Unchecked
    Save-Tree 'failure'
    throw "FAIL: waited ${seconds}s for $what"
}
function Invoke-Press($node) {
    $area = $node.Current.BoundingRectangle
    [void][Desktop.Native]::SetCursorPos([int]($area.X + $area.Width / 2), [int]($area.Y + $area.Height / 2))
    [Desktop.Native]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
    [Desktop.Native]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 500
}

try {
    [void](Wait-For 'the window opened' { (Get-Nodes).Count -gt 0 })
    [void][Desktop.Native]::SetForegroundWindow($process.MainWindowHandle)
    $entry = Wait-For 'the welcome drew' { Find-Words 'I already have an account' }
    Start-Sleep 2
    Save-Shot '1-welcome'
    Save-Tree '1-welcome'

    Invoke-Press $entry
    [void](Wait-For 'a press opened sign-in' { Find-Words 'Forgot your password?' })
    # Drawn only from the server's own list, which needs no account.
    [void](Wait-For 'the server answered' { Find-Words 'Continue with Google' })
    Start-Sleep 2
    Save-Shot '2-sign-in'
    Save-Tree '2-sign-in'
    if (Find-Words 'This session lasts until you close OpenBudget.') {
        throw 'FAIL: the app cannot keep a sign-in (secure-store)'
    }

    # The fields are Edit controls that UI Automation reports as panes.
    $fields = @(Get-Nodes | Where-Object { $_.Current.ClassName -eq 'Edit' })
    if ($fields.Count -lt 2) { throw "FAIL: expected two fields, found $($fields.Count)" }
    $button = Get-Nodes | Where-Object {
        $_.Current.ControlType -eq [Windows.Automation.ControlType]::Button -and $_.Current.Name -eq 'Sign in'
    } | Select-Object -First 1

    $shot = [Drawing.Bitmap]::FromFile("$Out/2-sign-in.png")
    $share = Get-LabelShare $shot $button.Current.BoundingRectangle
    $shot.Dispose()
    Write-Host ('        {0:P0} of the middle of "Sign in" stands out' -f $share)
    $outcome = if ($share -ge 0.05) { 'ok' } else { 'fault' }
    "button-label`t$outcome`tThe label of the Sign in button does not stand out from what is behind it." |
        Set-Content "$Out/results.txt"

    # An email and no password: the form refuses that itself, so nothing is
    # ever sent. It would ask for the email had the typing been lost.
    Invoke-Press $fields[0]
    [Windows.Forms.SendKeys]::SendWait('desktop-check@example.com')
    Invoke-Press $button
    [void](Wait-For 'the email was typed' { Find-Words 'Enter your password.' })
    Invoke-Press $fields[1]
    [Windows.Forms.SendKeys]::SendWait('never sent')
    [void](Wait-For 'the password was typed' { -not (Find-Words 'Enter your password.') })
    Start-Sleep 1
    Save-Shot '3-typed'
    Save-Tree '3-typed'
    if ($process.HasExited) { throw 'FAIL: the app exited' }
    Write-Host 'PASS'
} finally {
    if (-not $process.HasExited) { $process.Kill() }
}
