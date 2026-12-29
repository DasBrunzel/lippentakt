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
$quelle = 'ffmpeg\bin\ffmpeg-9.0.2.tar.xz'
foreach ($d in 'ffmpeg\bin\ffmpeg.exe', 'ffmpeg\bin\ffprobe.exe', $quelle) {
    if (-not (Test-Path $d)) { throw "$d fehlt, siehe ffmpeg\FFmpeg-HINWEIS.txt" }
}
cargo build --release --locked --target-dir target\dist
if ($LASTEXITCODE -ne 0) { throw 'Der Bau ist fehlgeschlagen.' }
$exe = 'target\dist\release\lippentakt.exe'
$inhalt = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes((Resolve-Path $exe)))
if ($inhalt.Contains("Users\$env:USERNAME")) { throw 'Der Benutzername steht noch in der EXE.' }
$ordner = "dist\Lippentakt-v$version"
New-Item -ItemType Directory -Force "$ordner\ffmpeg" | Out-Null
Copy-Item $exe "$ordner\Lippentakt.exe"
Copy-Item README.md, DRITTLIZENZEN.txt $ordner
Copy-Item bilder $ordner -Recurse -Force
if (Test-Path LICENSE) { Copy-Item LICENSE $ordner }
Copy-Item ffmpeg\bin\ffmpeg.exe, ffmpeg\bin\ffprobe.exe $ordner
$texte = Get-ChildItem ffmpeg -File
Copy-Item $texte.FullName "$ordner\ffmpeg"
# Die LGPL verlangt den passenden Quellcode zum mitgelieferten ffmpeg.
Compress-Archive -Force -Path (@($texte.FullName) + $quelle) -DestinationPath "dist\Lippentakt-v$version-ffmpeg-quellcode.zip"
Compress-Archive -Force -Path $ordner -DestinationPath "dist\Lippentakt-v$version-windows-x64.zip"
Get-FileHash "dist\Lippentakt-v$version-*.zip" | Format-List Hash, Path
