# Stands in for Microsoft's service in a pull request: signs with a certificate
# made here, which only this computer trusts. The timestamp is a real one.
#
# usage: rehearse-windows.ps1 sign     signs the files that FILES names, one a line
#        rehearse-windows.ps1 refuse   checks that check-signatures.ps1 refuses
#                                      each way the first of them can be wrong
param([Parameter(Mandatory)][ValidateSet('sign', 'refuse')][string]$Mode)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_EVENT_NAME -ne 'pull_request') { throw 'a rehearsal belongs to a pull request' }
$signer = 'OpenBudget rehearsal'
$signtool = & "$PSScriptRoot\signtool.ps1"
$files = @($env:FILES -split '\r?\n' | Where-Object { $_ })
if (-not $files) { throw 'FILES names no file' }

function New-Certificate([string]$name, [switch]$Untrusted) {
    $made = New-SelfSignedCertificate -Type CodeSigningCert -Subject "CN=$name" `
        -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddDays(2)
    if (-not $Untrusted) {
        $trusted = [Security.Cryptography.X509Certificates.X509Store]::new('Root', 'LocalMachine')
        $trusted.Open('ReadWrite')
        $trusted.Add([Security.Cryptography.X509Certificates.X509Certificate2]::new($made.RawData))
        $trusted.Close()
    }
    $made
}
function Add-Signature($certificate, [string[]]$to, [switch]$NoTimestamp) {
    $timestamp = @(if (-not $NoTimestamp) { '/tr', 'http://timestamp.acs.microsoft.com', '/td', 'SHA256' })
    & $signtool sign /sha1 $certificate.Thumbprint /fd SHA256 @timestamp `
        /d OpenBudget /du https://openbudget.fun $to
    if ($LASTEXITCODE -ne 0) { throw "signtool ended with $LASTEXITCODE" }
}

if ($Mode -eq 'sign') {
    # The second round uses the certificate that the first one made.
    $certificate = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert |
        Where-Object Subject -EQ "CN=$signer" | Select-Object -First 1
    if (-not $certificate) { $certificate = New-Certificate $signer }
    Add-Signature $certificate $files
    exit
}

$folder = New-Item -ItemType Directory (Join-Path $env:RUNNER_TEMP "refuse-$([guid]::NewGuid())")
function Assert-Refused([string]$what, [string]$because, [scriptblock]$prepare) {
    $file = Join-Path $folder "$what.exe"
    Copy-Item -LiteralPath $files[0] $file
    & $prepare $file | Out-Null
    try {
        & "$PSScriptRoot\check-signatures.ps1" -Signer $signer -Files $file
    } catch {
        if ("$_" -notmatch $because) { throw "$what was refused for another reason: $_" }
        Write-Host "refused, $what`: $_"
        return
    }
    throw "a file that is $what was accepted"
}
$good = New-Certificate $signer
$other = New-Certificate 'Somebody else'
$unknown = New-Certificate $signer -Untrusted
Assert-Refused 'not signed' 'NotSigned' { }
Assert-Refused 'signed by somebody else' "signed by 'Somebody else'" { Add-Signature $other $args[0] }
Assert-Refused 'signed with a certificate nobody trusts' 'not trusted' { Add-Signature $unknown $args[0] }
Assert-Refused 'signed without a timestamp' 'has no timestamp' { Add-Signature $good $args[0] -NoTimestamp }
Assert-Refused 'changed after it was signed' 'HashMismatch' {
    Add-Signature $good $args[0]
    $bytes = [IO.File]::ReadAllBytes($args[0])
    $middle = [int]($bytes.Length / 2)
    $bytes[$middle] = $bytes[$middle] -bxor 1
    [IO.File]::WriteAllBytes($args[0], $bytes)
}
# `sign` starts afresh, so that it is the same whether or not this ran.
Remove-Item "Cert:\CurrentUser\My\$($good.Thumbprint)", "Cert:\CurrentUser\My\$($unknown.Thumbprint)"
Remove-Item $folder -Recurse
