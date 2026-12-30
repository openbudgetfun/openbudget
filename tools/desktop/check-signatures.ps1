# Stops unless every file is signed in the expected name, has a timestamp, and
# is trusted by this computer. The certificates last about three days, so a file
# without a timestamp would stop being trusted that soon.
#
# usage: check-signatures.ps1 -Signer <name on the certificate> <file>...
param(
    [Parameter(Mandatory)][string]$Signer,
    [Parameter(Mandatory, ValueFromRemainingArguments)][string[]]$Files
)
$ErrorActionPreference = 'Stop'
$signtool = & "$PSScriptRoot\signtool.ps1"

foreach ($file in $Files) {
    $signature = Get-AuthenticodeSignature -LiteralPath $file
    if ($signature.Status -ne 'Valid') {
        throw "$file is not signed properly: $($signature.Status). $($signature.StatusMessage)"
    }
    if ($signature.SignatureType -ne 'Authenticode') { throw "$file holds no signature of its own" }
    $name = $signature.SignerCertificate.GetNameInfo('SimpleName', $false)
    if ($name -cne $Signer) { throw "$file is signed by '$name', not '$Signer'" }
    if (-not $signature.TimeStamperCertificate) { throw "$file has no timestamp" }
    $clock = $signature.TimeStamperCertificate.GetNameInfo('SimpleName', $false)

    # Ends with 2 for a warning, such as a missing timestamp.
    $said = & $signtool verify /pa /all /tw $file 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) { throw "signtool refuses ${file}: $said" }
    Write-Host "signed by '$name', timestamp by '$clock', signtool verify /pa passes: $file"
}
