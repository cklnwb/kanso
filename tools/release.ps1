param(
    [string]$Exe,
    [string]$Key = "$HOME\.kanso\update-key.pem",
    [string]$Out = "$PSScriptRoot\..\dist\release"
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..").Path
if (-not $Exe) {
    $env:RUSTFLAGS = "-C target-feature=+crt-static --remap-path-prefix=$HOME\.cargo=cargo --remap-path-prefix=$root=kanso --remap-path-prefix=$HOME\.rustup=rustup"
    try {
        cargo build --release --manifest-path "$root\Cargo.toml" --target-dir "$root\target\public"
        if ($LASTEXITCODE) { throw 'The build failed' }
    } finally { $env:RUSTFLAGS = $null }
    $Exe = "$root\target\public\release\kanso.exe"
}
$version = [regex]::Match([IO.File]::ReadAllText("$root\Cargo.toml"), '(?m)^version = "([\d.]+)"').Groups[1].Value
$shown = (Get-Item $Exe).VersionInfo.ProductVersion
if ($shown -ne $version) { throw "The version of the exe ($shown) differs from Cargo.toml ($version)" }

$ec = [Security.Cryptography.ECDsa]::Create()
$ec.ImportFromPem([IO.File]::ReadAllText($Key))
$hash = (Get-FileHash $Exe -Algorithm SHA256).Hash.ToLower()
$text = [Text.Encoding]::UTF8.GetBytes("kanso-update`n$version`n$hash`n")
$sig = [Convert]::ToHexString($ec.SignData($text, [Security.Cryptography.HashAlgorithmName]::SHA256)).ToLower()

New-Item -ItemType Directory -Force $Out | Out-Null
Copy-Item $Exe "$Out\kanso.exe" -Force
[IO.File]::WriteAllText("$Out\update.json", (@{ version = $version; sha256 = $hash; sig = $sig } | ConvertTo-Json))
"Created v$version in $((Resolve-Path $Out).Path)"
