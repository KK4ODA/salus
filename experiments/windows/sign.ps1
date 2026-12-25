# Signs one file with the test certificate that the workflow made.
param([Parameter(Mandatory)][string]$File)
$certificate = Get-Item "Cert:\CurrentUser\My\$env:TEST_CERTIFICATE"
Set-AuthenticodeSignature -FilePath $File -Certificate $certificate -HashAlgorithm SHA256 | Out-Null
if (-not (Get-AuthenticodeSignature $File).SignerCertificate) { throw "$File is not signed" }
