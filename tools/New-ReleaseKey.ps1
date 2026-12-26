# One-time bootstrap only. Never rotate an already published trust anchor here.
$ErrorActionPreference = 'Stop'
if (!$IsWindows) {throw 'Use PowerShell 7 on Windows'}
$folder = Join-Path $env:LOCALAPPDATA 'CampfireSigning'
$key = Join-Path $folder 'release-v1.dpapi'
$public = Join-Path $PSScriptRoot '../src/release.pub'
if ((Test-Path -LiteralPath $key) -or (Test-Path -LiteralPath $public)) {throw 'A key already exists'}
$env:NODE_OPTIONS = ''
$raw = node -e "const k=require('node:crypto').generateKeyPairSync('ed25519');console.log(k.privateKey.export({format:'der',type:'pkcs8'}).toString('base64'));console.log(k.publicKey.export({format:'der',type:'spki'}).subarray(-32).toString('base64'))"
if ($LASTEXITCODE -or $raw.Count -ne 2) {throw 'Key generation failed'}
$priv = [Convert]::FromBase64String($raw[0])
$pub = [Convert]::FromBase64String($raw[1])
$raw = $null
try {
    $cipher = [Security.Cryptography.ProtectedData]::Protect($priv,$pub,'CurrentUser')
    [IO.Directory]::CreateDirectory($folder) | Out-Null
    $file = [IO.File]::Open($key,'CreateNew','Write','None')
    try { $file.Write($cipher); $file.Flush($true) } finally { $file.Dispose() }
    [IO.File]::WriteAllBytes($public,$pub)
} finally { [Array]::Clear($priv,0,$priv.Length) }
Write-Output 'Signing key protected with DPAPI. Public key written to src/release.pub.'
