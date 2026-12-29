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

1. ZIP unter **Releases** herunterladen und entpacken.
2. [ffmpeg](https://ffmpeg.org/download.html) installieren, oder `ffmpeg.exe` und `ffprobe.exe` neben `Lippentakt.exe` legen.
3. `Lippentakt.exe` starten und den Projektordner wählen.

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

`release.ps1` baut das ZIP zum Weitergeben.

## Lizenzen

Lippentakt steht unter der [MIT-Lizenz](LICENSE). Die Lizenzen der verwendeten Bibliotheken stehen in [DRITTLIZENZEN.txt](DRITTLIZENZEN.txt). ffmpeg wird nicht mitgeliefert.

---

no0bz production
