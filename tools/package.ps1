# Builds the game for other computers: a folder and a zip in target\dist.
#
#   powershell -ExecutionPolicy Bypass -File tools\package.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
Set-Location $root

# crt-static puts Microsoft's C runtime into the program, so nobody has to install it.
# The remaps keep folder names of this computer, which contain the user name, out of the program.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$rustup = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { "$env:USERPROFILE\.rustup" }
$old = $env:CARGO_ENCODED_RUSTFLAGS
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "-Ctarget-feature=+crt-static",
    "--remap-path-prefix=$cargoHome=cargo",
    "--remap-path-prefix=$rustup=rustup"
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

$version = ([regex]'(?m)^version = "(.+)"').Match((Get-Content Cargo.toml -Raw)).Groups[1].Value
$name = "glade-$version-windows"
$dist = "$root\target\dist"
if (Test-Path $dist) { Remove-Item -Recurse -Force $dist }
New-Item -ItemType Directory "$dist\$name" | Out-Null
Copy-Item "target\release\glade.exe" "$dist\$name"
Copy-Item -Recurse "assets" "$dist\$name"

@"
Glade $version

Start glade.exe. It needs Windows 10 or 11 and a graphics card with Vulkan.

WASD          walk
E             wake the lantern, or let it sleep
Right mouse   turn the view
Mouse wheel   zoom
Esc           menu
F1            values you can change, and GPU times

Your game and a log file are in %APPDATA%\Glade.
"@ | Set-Content -Encoding utf8 "$dist\$name\README.txt"

# The licences of the libraries ask to be passed on with the program.
$used = @{}
foreach ($line in $tree) { $part = $line -split " "; $used["$($part[0]) $($part[1].TrimStart('v'))"] = $true }
$text = New-Object System.Text.StringBuilder
foreach ($package in ($metadata | ConvertFrom-Json).packages | Sort-Object name, version) {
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
