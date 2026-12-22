# Builds a game for other computers: a folder and a zip in target\dist.
#
#   powershell -ExecutionPolicy Bypass -File tools\package.ps1 samples\glade
#
# It takes the folder of any game, also one outside of this repository. If there is a README.txt next
# to the game's Cargo.toml, it goes into the package.
param([Parameter(Mandatory)][string]$Game)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
$game = (Resolve-Path $Game).Path
Set-Location $game

# crt-static puts Microsoft's C runtime into the program, so nobody has to install it.
# The remaps keep folder names of this computer, which can contain the user name, out of the program.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$rustup = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { "$env:USERPROFILE\.rustup" }
$old = $env:CARGO_ENCODED_RUSTFLAGS
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "-Ctarget-feature=+crt-static",
    "--remap-path-prefix=$cargoHome=cargo",
    "--remap-path-prefix=$rustup=rustup",
    "--remap-path-prefix=$root=engine",
    "--remap-path-prefix=$game=game"
) -join [char]0x1f
# Cargo reports progress as errors, which would stop this script.
$ErrorActionPreference = "Continue"
cargo build --release --locked
$failed = $LASTEXITCODE -ne 0
$metadata = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc
$tree = cargo tree --prefix none --edges normal --format "{p}"
$ErrorActionPreference = "Stop"
$env:CARGO_ENCODED_RUSTFLAGS = $old
if ($failed) { throw "the build failed" }

$metadata = $metadata | ConvertFrom-Json
$package = $metadata.packages | Where-Object { $_.manifest_path -eq "$game\Cargo.toml" }
$name = "$($package.name)-$($package.version)-windows"
$target = $metadata.target_directory
$dist = "$target\dist"
foreach ($old in "$dist\$name", "$dist\$name.zip") { if (Test-Path $old) { Remove-Item -Recurse -Force $old } }
New-Item -ItemType Directory "$dist\$name" | Out-Null
Copy-Item "$target\release\$($package.name).exe" "$dist\$name"
Copy-Item -Recurse "$game\assets" "$dist\$name"
if (Test-Path "$game\README.txt") { Copy-Item "$game\README.txt" "$dist\$name" }

# The licences of the libraries ask to be passed on with the program.
$used = @{}
foreach ($line in $tree) { $part = $line -split " "; $used["$($part[0]) $($part[1].TrimStart('v'))"] = $true }
$text = New-Object System.Text.StringBuilder
foreach ($package in $metadata.packages | Sort-Object name, version) {
    if (-not $package.source -or -not $used["$($package.name) $($package.version)"]) { continue }
    [void]$text.AppendLine("=" * 80).AppendLine("$($package.name) $($package.version): $($package.license)")
    if ($package.repository) { [void]$text.AppendLine($package.repository) }
    $folder = Split-Path $package.manifest_path
    $files = Get-ChildItem $folder -Recurse -File | Where-Object { $_.Name -match '^(LICEN[SC]E|COPYING|NOTICE|OFL|UFL)' }
    foreach ($file in $files) { [void]$text.AppendLine().AppendLine([IO.File]::ReadAllText($file.FullName)) }
}
[IO.File]::WriteAllText("$dist\$name\THIRD-PARTY-LICENSES.txt", $text.ToString())

Compress-Archive "$dist\$name" "$dist\$name.zip"
"packaged $dist\$name.zip, {0:N1} MB" -f ((Get-Item "$dist\$name.zip").Length / 1MB)
