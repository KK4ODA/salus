# Builds the installer. Set PDFIUM_LIBRARY to pdfium.dll from
# https://github.com/bblanchon/pdfium-binaries, with its licenses beside bin.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$here = $PSScriptRoot
$root = Split-Path $here

Push-Location "$here\ui"
npm ci
npm run build
Pop-Location

Push-Location $root
cargo build --release -p salus-reader -p salus-garmin
Pop-Location

$runtime = "$here\runtime"
New-Item -ItemType Directory -Force "$runtime\licenses" | Out-Null
Copy-Item "$root\target\release\salus-reader.exe", "$root\target\release\salus-garmin.exe" $runtime
Copy-Item $env:PDFIUM_LIBRARY "$runtime\pdfium.dll"
$pdfium = Split-Path (Split-Path $env:PDFIUM_LIBRARY)
Copy-Item "$pdfium\LICENSE" "$runtime\licenses\pdfium.txt"
Copy-Item "$pdfium\licenses\*" "$runtime\licenses" -Recurse -ErrorAction SilentlyContinue
Copy-Item "$here\ui\node_modules\@fontsource\ibm-plex-sans\LICENSE" "$runtime\licenses\ibm-plex-sans.txt"

Push-Location $here
npx --yes '@tauri-apps/cli@2' build
Pop-Location
