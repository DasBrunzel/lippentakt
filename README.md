# Lippentakt

Einfaches Windows-Tool für Synchronaufnahmen: Führung ansehen, einsprechen, anhören, passt.

![Lippentakt mit Clipliste, Video, Timeline und Pegel](bilder/lippentakt.jpg)

*Das Bild zeigt ein gezeichnetes Demo-Projekt.*

## Was es kann

- Spielt zu jedem Clip die Führung (Vorschau mit Ton) und das Aufnahme-Video
- Nimmt deine Stimme passend zum Video auf, beliebig viele Takes pro Clip
- Entfernt Rauschen, dazu Noise Gate, Compressor und gleiche Lautstärke für alle Clips
- Stereo-Pegel mit Spitzenanzeige und Wellenformen, bei der Aufnahme live
- Merkt sich in einer Projektdatei, was offen, aufgenommen und fertig ist
- Arbeitet lokal auf deinem Rechner

## Loslegen

1. `Lippentakt-v…-windows-x64.zip` unter **Releases** herunterladen und ganz entpacken. ffmpeg ist schon dabei.
2. `Lippentakt.exe` starten und den Projektordner wählen.

Das Programm ist nicht signiert. Windows kann deshalb beim ersten Start eine Warnung zeigen.

## Projektordner

```
MeinFilm/
  Fuehrung/Anna/S01_Anna_Fuehrung.mp4    Vorschau mit Ton
  Aufnahme/Anna/S01_Anna_Aufnahme.mp4    Video zum Einsprechen
```

`Fuehrung` und `Aufnahme` müssen vorhanden sein, darin ein Ordner pro Rolle. Den Rest legt Lippentakt an:

```
  MeinFilm.lippentakt                    Projektdatei
  record/Takes/...                       Originalaufnahmen ohne Bearbeitung
  record/Fertig/Anna/S01_Anna.wav        fertige Stimme, 48 kHz, 24 Bit, mono
```

Die fertigen Dateien sind genau so lang wie der Clip.

## Bedienung

| Knopf | Taste | Wirkung |
|---|---|---|
| Führung | F | Vorschau ansehen |
| Proben | P | ohne Mikrofon mitsprechen |
| Aufnehmen | R | nimmt auf, stoppt am Clip-Ende von selbst |
| Anhören | Leertaste | Take mit bearbeitetem Klang zum Bild |
| Passt! | Enter | speichert die fertige Datei |

Mikrofon und Kopfhörer wählst du im Menü **Audio**. Bitte Kopfhörer tragen, sonst nimmt das Mikrofon den Filmton mit auf.
Die Klangregler ändern nie die Originalaufnahme.

## Selbst bauen

Mit [Rust](https://rustup.rs) (entwickelt mit 1.99) unter Windows:

```powershell
cargo build --release
```

Zum Starten müssen `ffmpeg.exe` und `ffprobe.exe` neben der EXE liegen oder installiert sein.

`release.ps1` baut das ZIP zum Weitergeben. Dafür müssen `ffmpeg.exe`, `ffprobe.exe` und das Quellpaket in `ffmpeg/bin` liegen.

## Lizenzen

Lippentakt steht unter der [MIT-Lizenz](LICENSE). Die Lizenzen der verwendeten Bibliotheken stehen in [DRITTLIZENZEN.txt](DRITTLIZENZEN.txt). 

Diese Software nutzt [FFmpeg](https://ffmpeg.org) unter der [LGPL 2.1](https://www.gnu.org/licenses/old-licenses/lgpl-2.1.html). Der passende Quellcode liegt bei jedem Release, die Bauanleitung im Ordner [ffmpeg](ffmpeg/FFmpeg-HINWEIS.txt).

---

no0bz production
