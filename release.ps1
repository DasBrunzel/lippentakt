# Baut die Version zum Weitergeben: dist\Lippentakt-v<Version>-windows-x64.zip
# Die Pfade des eigenen Rechners (samt Benutzername) werden dabei nicht in die EXE geschrieben.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
# Mit 0x1f getrennt, damit Leerzeichen in Pfaden nicht stören. Die letzte passende Regel gilt.
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$env:USERPROFILE=home",
    "--remap-path-prefix=$PSScriptRoot=lippentakt",
    '-Clink-arg=/PDBALTPATH:%_PDB%'
) -join [char]0x1f
cargo build --release --locked --target-dir target\dist
if ($LASTEXITCODE -ne 0) { throw 'Der Bau ist fehlgeschlagen.' }
$exe = 'target\dist\release\lippentakt.exe'
$inhalt = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes((Resolve-Path $exe)))
if ($inhalt.Contains("Users\$env:USERNAME")) { throw 'Der Benutzername steht noch in der EXE.' }
$ordner = "dist\Lippentakt-v$version"
New-Item -ItemType Directory -Force $ordner | Out-Null
Copy-Item $exe "$ordner\Lippentakt.exe"
Copy-Item README.md, DRITTLIZENZEN.txt $ordner
Copy-Item bilder $ordner -Recurse -Force
if (Test-Path LICENSE) { Copy-Item LICENSE $ordner }
Compress-Archive -Force -Path $ordner -DestinationPath "dist\Lippentakt-v$version-windows-x64.zip"
Get-FileHash "dist\Lippentakt-v$version-windows-x64.zip" | Format-List Hash, Path
