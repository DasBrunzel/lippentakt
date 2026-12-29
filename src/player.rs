//! Spielt einen Clip ab: ffmpeg liefert Bilder und Ton, die Tonausgabe gibt den Takt vor.

use crate::{
    audio::{Ausgabe, Mikrofon, Regler, Rohaufnahme, Spur},
    dsp::{self, Klang, RATE},
    projekt,
};
use eframe::egui::ColorImage;
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        mpsc::{Receiver, TryRecvError, channel, sync_channel},
    },
    thread,
    time::Instant,
};

const BREITE: usize = 1280;
const HOEHE: usize = 720;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Modus {
    Fuehrung,
    Proben,
    Aufnahme,
    Anhoeren(u32),
}

struct Geladen {
    spur: Spur,
    fps: f64,
    laenge: usize,
}

pub struct Player {
    pub modus: Modus,
    pub clip: usize,
    geladen: Receiver<Result<Geladen, String>>,
    bilder: Receiver<ColorImage>,
    wartend: Option<ColorImage>,
    naechstes: usize,
    fps: f64,
    pub laenge: usize,
    ausgabe: Option<Ausgabe>,
    regler: Arc<Regler>,
    geraet: Option<String>,
}

pub enum Ereignis {
    Laeuft,
    Fertig,
}

fn befehl(name: &str) -> Command {
    // Ein ffmpeg neben dem Programm hat Vorrang vor dem installierten.
    let lokal = std::env::current_exe()
        .ok()
        .and_then(|p| Some(p.parent()?.join(format!("{name}.exe"))))
        .filter(|p| p.is_file());
    let mut c = Command::new(lokal.unwrap_or_else(|| PathBuf::from(name)));
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // kein Konsolenfenster
    c.stdin(Stdio::null()).stderr(Stdio::null());
    c
}

pub fn ffmpeg_da() -> bool {
    ["ffmpeg", "ffprobe"]
        .iter()
        .all(|n| befehl(n).arg("-version").output().is_ok_and(|o| o.status.success()))
}

/// Bildrate und Länge in Sekunden
fn eigenschaften(video: &Path) -> Option<(f64, f64)> {
    let o = befehl("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=r_frame_rate,duration"])
        .args(["-of", "default=nk=1:nw=1"])
        .arg(video)
        .output()
        .ok()?;
    let t = String::from_utf8_lossy(&o.stdout).into_owned();
    let mut z = t.lines();
    let (a, b) = z.next()?.trim().split_once('/')?;
    let fps = a.parse::<f64>().ok()? / b.parse::<f64>().ok()?;
    let dauer = z.next()?.trim().parse::<f64>().ok()?;
    (fps > 0.0 && dauer > 0.0).then_some((fps, dauer))
}

pub fn ton(video: &Path) -> Result<Vec<[f32; 2]>, String> {
    let o = befehl("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(video)
        .args(["-vn", "-ac", "2", "-ar", &RATE.to_string(), "-f", "f32le", "-"])
        .output()
        .map_err(|e| format!("ffmpeg startet nicht: {e}"))?;
    let f = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    Ok(o.stdout.chunks_exact(8).map(|b| [f(&b[..4]), f(&b[4..])]).collect())
}

fn laden(video: &Path, take: Option<(PathBuf, Klang)>) -> Result<Geladen, String> {
    thread::scope(|s| {
        let film = s.spawn(|| ton(video));
        let info = s.spawn(|| eigenschaften(video));
        let (roh, bearbeitet) = match take {
            Some((p, k)) => {
                let roh = projekt::wav_lesen(&p)?;
                let b = dsp::bearbeiten(&roh, &k);
                (roh, b)
            }
            None => (vec![], vec![]),
        };
        let (fps, dauer) = info.join().unwrap().ok_or("Das Video lässt sich nicht lesen.")?;
        let laenge = (dauer * RATE as f64).round() as usize;
        let mut film = film.join().unwrap()?;
        film.resize(laenge, [0.0; 2]);
        Ok(Geladen { spur: Spur { film, roh, bearbeitet }, fps, laenge })
    })
}

impl Player {
    pub fn starten(
        modus: Modus,
        clip: usize,
        video: PathBuf,
        take: Option<(PathBuf, Klang)>,
        geraet: Option<String>,
        regler: Arc<Regler>,
    ) -> Self {
        let (tx, geladen) = channel();
        let v = video.clone();
        thread::spawn(move || {
            let _ = tx.send(laden(&v, take));
        });
        // Kleiner Vorrat an Bildern; ist er voll, wartet ffmpeg.
        let (tx, bilder) = sync_channel(16);
        thread::spawn(move || {
            let filter = format!(
                "scale={BREITE}:{HOEHE}:force_original_aspect_ratio=decrease,pad={BREITE}:{HOEHE}:-1:-1"
            );
            let Ok(mut kind) = befehl("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(&video)
                .args(["-an", "-vf", &filter, "-pix_fmt", "rgba", "-f", "rawvideo", "-"])
                .stdout(Stdio::piped())
                .spawn()
            else {
                return;
            };
            let mut aus = kind.stdout.take().unwrap();
            let mut buf = vec![0u8; BREITE * HOEHE * 4];
            while aus.read_exact(&mut buf).is_ok() {
                if tx.send(ColorImage::from_rgba_premultiplied([BREITE, HOEHE], &buf)).is_err() {
                    break; // Player wurde geschlossen
                }
            }
            let _ = kind.kill();
            let _ = kind.wait();
        });
        Self {
            modus,
            clip,
            geladen,
            bilder,
            wartend: None,
            naechstes: 0,
            fps: 1.0,
            laenge: 0,
            ausgabe: None,
            regler,
            geraet,
        }
    }

    pub fn dauer(&self) -> f64 {
        self.laenge as f64 / RATE as f64
    }
    pub fn position(&self) -> Option<f64> {
        self.ausgabe.as_ref()?.position()
    }

    /// Einmal pro Bildschirmbild aufrufen. `zeigen` bekommt das jeweils fällige Videobild.
    pub fn schritt(
        &mut self,
        mikrofon: Option<&Mikrofon>,
        zeigen: impl FnOnce(ColorImage),
    ) -> Result<Ereignis, String> {
        if self.wartend.is_none() {
            self.wartend = self.bilder.try_recv().ok();
        }
        let Some(ausgabe) = &self.ausgabe else {
            // Ton erst starten, wenn auch das erste Bild da ist
            if self.wartend.is_none() {
                return match self.geladen.try_recv() {
                    Ok(Err(e)) => Err(e),
                    Ok(Ok(g)) => {
                        // Ergebnis zurücklegen, bis das Bild kommt
                        let (tx, rx) = channel();
                        let _ = tx.send(Ok(g));
                        self.geladen = rx;
                        Ok(Ereignis::Laeuft)
                    }
                    Err(_) => Ok(Ereignis::Laeuft),
                };
            }
            match self.geladen.try_recv() {
                Ok(g) => {
                    let g = g?;
                    (self.fps, self.laenge) = (g.fps, g.laenge);
                    if self.modus == Modus::Aufnahme {
                        mikrofon.ok_or("Kein Mikrofon bereit.")?.aufnahme_starten(self.dauer());
                    }
                    let a = Ausgabe::starten(self.geraet.as_deref(), g.spur, self.regler.clone())?;
                    self.ausgabe = Some(a);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => return Err("Das Video lässt sich nicht laden.".into()),
            }
            return Ok(Ereignis::Laeuft);
        };
        if ausgabe.defekt() {
            return Err("Die Verbindung zum Kopfhörer ist abgebrochen.".into());
        }
        let Some(pos) = ausgabe.position() else { return Ok(Ereignis::Laeuft) };
        let mut bild = None;
        while self.naechstes as f64 <= pos * self.fps {
            let Some(b) = self.wartend.take().or_else(|| self.bilder.try_recv().ok()) else { break };
            bild = Some(b);
            self.naechstes += 1;
        }
        bild.map(zeigen);
        // Bei der Aufnahme etwas nachlaufen lassen, damit das Mikrofon alles geliefert hat
        let nachlauf = if self.modus == Modus::Aufnahme { 0.4 } else { 0.1 };
        Ok(if pos > self.dauer() + nachlauf { Ereignis::Fertig } else { Ereignis::Laeuft })
    }

    pub fn anfang(&self) -> Option<Instant> {
        self.ausgabe.as_ref()?.anfang()
    }

    pub fn zuschneiden(&self, roh: Rohaufnahme) -> Result<(Vec<f32>, bool), String> {
        roh.zuschneiden(self.anfang().ok_or("Die Wiedergabe lief nicht.")?, self.laenge)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{audio::{AtomicF32, geraete}, dsp::db};
    use std::{sync::atomic::AtomicBool, time::Duration};

    #[test]
    #[ignore]
    fn geraete_auflisten() {
        for g in [geraete(true), geraete(false)].concat() {
            println!("{} | {}", g.id, g.name);
        }
    }

    #[test]
    #[ignore]
    fn zeitstempel_zeigen() {
        let kabel = std::env::var("LIPPENTAKT_KABEL").unwrap();
        let video = PathBuf::from(std::env::var("LIPPENTAKT_VIDEO").unwrap());
        let finde = |ein| geraete(ein).into_iter().find(|g| g.name.contains(&kabel)).unwrap().id;
        let mik = Mikrofon::oeffnen(Some(&finde(true))).unwrap();
        let regler =
            Arc::new(Regler { film: AtomicF32::neu(1.0), original: AtomicBool::new(false) });
        let mut p = Player::starten(Modus::Aufnahme, 0, video, None, Some(finde(false)), regler);
        while matches!(p.schritt(Some(&mik), |_| ()).unwrap(), Ereignis::Laeuft) {
            thread::sleep(Duration::from_millis(4));
        }
        mik.aufnahme_beenden().unwrap().diagnose(p.anfang().unwrap());
    }

    /// Ganzer Weg über ein virtuelles Kabel, stumm für den Nutzer:
    ///   LIPPENTAKT_KABEL="Steam Streaming Microphone" LIPPENTAKT_VIDEO=clip.mp4 cargo test -- --ignored
    /// Mit LIPPENTAKT_MITSCHNITT=1 ohne Kabel-Laufzeit direkt am Ausgabegerät; nur dann ist der
    /// absolute Versatz aussagekräftig.
    #[test]
    #[ignore]
    fn aufnahme_ist_synchron_zum_video() {
        let kabel = std::env::var("LIPPENTAKT_KABEL").unwrap();
        let video = PathBuf::from(std::env::var("LIPPENTAKT_VIDEO").unwrap());
        let finde = |ein| {
            geraete(ein).into_iter().find(|g| g.name.contains(&kabel)).expect("Kabel fehlt").id
        };
        let direkt = std::env::var_os("LIPPENTAKT_MITSCHNITT").is_some();
        let mik = if direkt {
            Mikrofon::mitschnitt(&finde(false))
        } else {
            Mikrofon::oeffnen(Some(&finde(true)))
        }
        .unwrap();
        let mut alle = vec![];
        let regler =
            Arc::new(Regler { film: AtomicF32::neu(1.0), original: AtomicBool::new(false) });
        for lauf in 0..3 {
            let mut p =
                Player::starten(Modus::Aufnahme, 0, video.clone(), None, Some(finde(false)), regler.clone());
            let (mut bilder, mut spaet) = (0, 0f64);
            let t0 = Instant::now();
            loop {
                let mut neu = false;
                let e = p.schritt(Some(&mik), |_| neu = true).unwrap();
                if neu {
                    bilder += 1;
                    let pos = p.position().unwrap();
                    spaet = spaet.max(pos - (p.naechstes - 1) as f64 / p.fps);
                }
                if matches!(e, Ereignis::Fertig) {
                    break;
                }
                assert!(t0.elapsed() < Duration::from_secs(60));
                thread::sleep(Duration::from_millis(4));
            }
            let (x, aussetzer) = p.zuschneiden(mik.aufnahme_beenden().unwrap()).unwrap();
            let soll: Vec<f32> = ton(&video).unwrap().iter().map(|s| (s[0] + s[1]) / 2.0).collect();
            assert_eq!(x.len(), p.laenge);
            // Normierte Kreuzkorrelation, ±600 ms: erst grob, dann genau
            let n = x.len().min(soll.len()) - 30_000;
            let k = |v: i64, schritt: usize| -> f64 {
                let (mut xy, mut xx, mut yy) = (0f64, 1e-12, 1e-12);
                for i in (30_000..n).step_by(schritt) {
                    let (a, b) = (x[(i as i64 + v) as usize] as f64, soll[i] as f64);
                    (xy, xx, yy) = (xy + a * b, xx + a * a, yy + b * b);
                }
                xy / (xx * yy).sqrt()
            };
            let such = |r: std::ops::Range<i64>, w, s| {
                r.step_by(w).map(|v| (k(v, s), v)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap().1
            };
            let grob = such(-28_800..28_800, 4, 7);
            let v = such(grob - 40..grob + 40, 1, 1);
            let spitze = db(x.iter().fold(0f32, |m, s| m.max(s.abs())));
            println!("  Übereinstimmung {:.3}, Pegel {spitze:.0} dB", k(v, 1));
            println!(
                "Lauf {lauf}: Versatz {:.1} ms, {bilder}/{} Bilder, max. Bildverzug {:.0} ms, Aussetzer {aussetzer}",
                v as f64 / 48.0,
                (p.dauer() * p.fps).round(),
                spaet * 1000.0
            );
            alle.push(v as f64 / 48.0);
        }
        let (min, max) = alle.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!(max - min < 10.0, "schwankt: {alle:?}");
        // Der Mitschnitt greift den Ton vor der Gerätelatenz ab (rund 10-25 ms), liegt also
        // etwas zu früh. Zu spät darf er nie liegen.
        assert!(!direkt || (min > -40.0 && max < 5.0), "daneben: {alle:?}");
    }
}
