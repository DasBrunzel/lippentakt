//! Mikrofon und Kopfhörer. Beide Datenströme tragen Zeitstempel derselben Uhr,
//! dadurch lässt sich die Aufnahme genau an den Anfang des Videos legen.

use crate::dsp::{RATE, resample};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct AtomicF32(AtomicU32);
impl AtomicF32 {
    pub fn neu(v: f32) -> Self {
        Self(AtomicU32::new(v.to_bits()))
    }
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    pub fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed)
    }
    fn max(&self, v: f32) {
        let _ = self.0.try_update(Relaxed, Relaxed, |b| {
            (v > f32::from_bits(b)).then_some(v.to_bits())
        });
    }
}

#[derive(Clone, PartialEq)]
pub struct Geraet {
    pub id: String,
    pub name: String,
}

pub fn geraete(eingang: bool) -> Vec<Geraet> {
    let host = cpal::default_host();
    let f = |d: cpal::Device| {
        Some(Geraet { id: d.id().ok()?.to_string(), name: geraete_name(&d) })
    };
    if eingang {
        host.input_devices().map(|d| d.filter_map(f).collect()).unwrap_or_default()
    } else {
        host.output_devices().map(|d| d.filter_map(f).collect()).unwrap_or_default()
    }
}

fn geraete_name(d: &cpal::Device) -> String {
    d.description().map(|x| x.name().to_string()).unwrap_or_else(|_| "Unbekannt".into())
}

fn waehlen(eingang: bool, id: Option<&str>) -> Result<cpal::Device, String> {
    let host = cpal::default_host();
    if let Some(id) = id {
        let gefunden = id.parse().ok().and_then(|id| host.device_by_id(&id));
        return gefunden.ok_or_else(|| "Das gewählte Audiogerät ist nicht angeschlossen.".into());
    }
    if eingang { host.default_input_device() } else { host.default_output_device() }
        .ok_or_else(|| "Kein Audiogerät gefunden.".into())
}

/// Schätzungen, wann Sample 0 aufgenommen bzw. gehört wurde. Der Median ist stabil
/// gegen einzelne verspätete Rückrufe.
fn median(v: &[Instant]) -> Option<Instant> {
    let mut v = v.to_vec();
    v.sort();
    v.get(v.len() / 2).copied()
}

// ---------- Mikrofon ----------

struct Puffer {
    /// verschachtelte Kanäle
    daten: Vec<f32>,
    anker: Vec<Instant>,
}

pub struct Mikrofon {
    _stream: cpal::Stream,
    pub name: String,
    pub rate: u32,
    kanaele: usize,
    /// links und rechts, bei Mono zweimal derselbe Wert
    pegel: Arc<[AtomicF32; 2]>,
    puffer: Arc<Mutex<Option<Puffer>>>,
    fehler: Arc<AtomicBool>,
}

pub struct Rohaufnahme {
    daten: Vec<f32>,
    anker: Vec<Instant>,
    rate: u32,
    kanaele: usize,
}

impl Mikrofon {
    pub fn oeffnen(id: Option<&str>) -> Result<Self, String> {
        let dev = waehlen(true, id)?;
        let name = geraete_name(&dev);
        let cfg = dev.default_input_config().map_err(|e| format!("Mikrofon „{name}“: {e}"))?;
        Self::aus_geraet(dev, name, cfg)
    }

    /// Nur für Tests: schneidet mit, was Windows an ein Ausgabegerät schickt.
    #[cfg(test)]
    pub fn mitschnitt(id: &str) -> Result<Self, String> {
        let dev = waehlen(false, Some(id))?;
        let cfg = dev.default_output_config().map_err(|e| e.to_string())?;
        Self::aus_geraet(dev, "Mitschnitt".into(), cfg)
    }

    fn aus_geraet(
        dev: cpal::Device,
        name: String,
        cfg: cpal::SupportedStreamConfig,
    ) -> Result<Self, String> {
        let (rate, kanaele) = (cfg.sample_rate(), cfg.channels() as usize);
        let pegel = Arc::new(<[AtomicF32; 2]>::default());
        let puffer = Arc::new(Mutex::new(None));
        let fehler = Arc::new(AtomicBool::new(false));

        fn bauen<T>(
            dev: &cpal::Device,
            cfg: cpal::StreamConfig,
            pegel: Arc<[AtomicF32; 2]>,
            puffer: Arc<Mutex<Option<Puffer>>>,
            fehler: Arc<AtomicBool>,
        ) -> Result<cpal::Stream, cpal::Error>
        where
            T: cpal::SizedSample,
            f32: cpal::FromSample<T>,
        {
            let (k, rate) = (cfg.channels as usize, cfg.sample_rate as f64);
            dev.build_input_stream(
                cfg,
                move |d: &[T], info: &cpal::InputCallbackInfo| {
                    let t = info.timestamp();
                    let start = Instant::now() - t.callback.saturating_duration_since(t.capture);
                    let mut spitze = [0f32; 2];
                    let mut p = puffer.lock().unwrap();
                    if let Some(p) = p.as_mut() {
                        let vorher = Duration::from_secs_f64((p.daten.len() / k) as f64 / rate);
                        p.anker.extend(start.checked_sub(vorher));
                    }
                    for (i, s) in d.iter().enumerate() {
                        let v: f32 = cpal::Sample::from_sample(*s);
                        if let Some(z) = spitze.get_mut(i % k) {
                            *z = z.max(v.abs());
                        }
                        if let Some(p) = p.as_mut() {
                            p.daten.push(v);
                        }
                    }
                    if k == 1 {
                        spitze[1] = spitze[0];
                    }
                    pegel[0].max(spitze[0]);
                    pegel[1].max(spitze[1]);
                },
                move |e: cpal::Error| {
                    if fatal(&e) {
                        fehler.store(true, Relaxed)
                    }
                },
                None,
            )
        }
        let c = cfg.config();
        let a = (pegel.clone(), puffer.clone(), fehler.clone());
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => bauen::<f32>(&dev, c, a.0, a.1, a.2),
            cpal::SampleFormat::I16 => bauen::<i16>(&dev, c, a.0, a.1, a.2),
            cpal::SampleFormat::I32 => bauen::<i32>(&dev, c, a.0, a.1, a.2),
            f => return Err(format!("Mikrofon „{name}“: Format {f} wird nicht unterstützt.")),
        }
        .and_then(|s| s.play().map(|_| s))
        .map_err(|e| format!("Mikrofon „{name}“: {e}"))?;
        Ok(Self { _stream: stream, name, rate, kanaele, pegel, puffer, fehler })
    }

    pub fn defekt(&self) -> bool {
        self.fehler.load(Relaxed)
    }
    /// Spitzenpegel seit dem letzten Abruf
    pub fn pegel(&self) -> [f32; 2] {
        std::array::from_fn(|k| {
            let v = self.pegel[k].get();
            self.pegel[k].set(0.0);
            v
        })
    }
    pub fn aufnahme_starten(&self, sekunden: f64) {
        let platz = ((sekunden + 5.0) * self.rate as f64) as usize * self.kanaele;
        let p = Puffer { daten: Vec::with_capacity(platz), anker: Vec::with_capacity(16_384) };
        *self.puffer.lock().unwrap() = Some(p);
    }
    pub fn aufnahme_beenden(&self) -> Option<Rohaufnahme> {
        let p = self.puffer.lock().unwrap().take()?;
        Some(Rohaufnahme { daten: p.daten, anker: p.anker, rate: self.rate, kanaele: self.kanaele })
    }
}

/// Meldungen wie „Puffer kurz leer“ beenden den Datenstrom nicht.
fn fatal(e: &cpal::Error) -> bool {
    use cpal::ErrorKind::*;
    matches!(e.kind(), DeviceNotAvailable | StreamInvalidated)
}

impl Rohaufnahme {
    #[cfg(test)]
    pub fn diagnose(&self, start: Instant) {
        let ms = |a: Instant| {
            a.saturating_duration_since(start).as_secs_f64() * 1e3
                - start.saturating_duration_since(a).as_secs_f64() * 1e3
        };
        let n = self.anker.len();
        println!("{} Hz, {} Kanäle, {} Blöcke, {:.2} s Ton", self.rate, self.kanaele, n,
            self.daten.len() as f64 / self.kanaele as f64 / self.rate as f64);
        for i in (0..n).step_by((n / 12).max(1)) {
            println!("Block {i}: Anker {:.1} ms nach Videostart", ms(self.anker[i]));
        }
        let halb = self.rate as usize / 2 * self.kanaele;
        let p: Vec<_> = self.daten.chunks(halb)
            .map(|c| format!("{:.0}", crate::dsp::db(c.iter().fold(0f32, |m, s| m.max(s.abs())))))
            .collect();
        println!("Pegel je halbe Sekunde: {}", p.join(" "));
    }

    /// Schneidet genau das Stück heraus, das zum Video gehört: `laenge` Samples mit 48 kHz
    /// ab dem Moment `start`. Der zweite Wert meldet Aussetzer.
    pub fn zuschneiden(self, start: Instant, laenge: usize) -> Result<(Vec<f32>, bool), String> {
        let anker = median(&self.anker).ok_or("Vom Mikrofon kam kein Ton.")?;
        let aussetzer = self.anker.iter().any(|a| {
            a.saturating_duration_since(anker).max(anker.saturating_duration_since(*a))
                > Duration::from_millis(40)
        });
        // Manche Audio-Interfaces liefern Stereo, das Mikrofon liegt oft nur links:
        // der lautere Kanal gewinnt.
        let kanal = |k: usize| self.daten.iter().skip(k).step_by(self.kanaele);
        let energie = |k: usize| kanal(k).map(|s| (*s as f64).powi(2)).sum::<f64>();
        let bester = (0..self.kanaele)
            .max_by(|&a, &b| energie(a).total_cmp(&energie(b)).then(b.cmp(&a)))
            .unwrap_or(0);
        let mono: Vec<f32> = kanal(bester).copied().collect();
        let x = resample(&mono, self.rate as f64, RATE as f64);
        let versatz = match start.checked_duration_since(anker) {
            Some(d) => (d.as_secs_f64() * RATE as f64).round() as i64,
            None => -((anker - start).as_secs_f64() * RATE as f64).round() as i64,
        };
        let aus = (0..laenge as i64)
            .map(|i| usize::try_from(i + versatz).ok().and_then(|j| x.get(j)).copied().unwrap_or(0.0))
            .collect();
        Ok((aus, aussetzer))
    }
}

// ---------- Kopfhörer ----------

pub struct Spur {
    pub film: Vec<[f32; 2]>,
    pub roh: Vec<f32>,
    pub bearbeitet: Vec<f32>,
}

/// Live veränderbare Regler
pub struct Regler {
    pub film: AtomicF32,
    pub original: AtomicBool,
}

pub struct Ausgabe {
    _stream: cpal::Stream,
    anker: Arc<Mutex<Vec<Instant>>>,
    fehler: Arc<AtomicBool>,
}

impl Ausgabe {
    pub fn starten(id: Option<&str>, spur: Spur, regler: Arc<Regler>) -> Result<Self, String> {
        let dev = waehlen(false, id)?;
        let name = geraete_name(&dev);
        let cfg = cpal::StreamConfig {
            channels: 2,
            sample_rate: RATE,
            buffer_size: cpal::BufferSize::Default,
        };
        let anker = Arc::new(Mutex::new(Vec::with_capacity(16_384)));
        let fehler = Arc::new(AtomicBool::new(false));
        let (a, f) = (anker.clone(), fehler.clone());
        let mut i = 0usize;
        let stream = dev
            .build_output_stream(
                cfg,
                move |d: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    let t = info.timestamp();
                    let hoerbar = Instant::now() + t.playback.saturating_duration_since(t.callback);
                    if i < spur.film.len() {
                        let vorher = Duration::from_secs_f64(i as f64 / RATE as f64);
                        a.lock().unwrap().extend(hoerbar.checked_sub(vorher));
                    }
                    let laut = regler.film.get();
                    let stimme = if regler.original.load(Relaxed) { &spur.roh } else { &spur.bearbeitet };
                    for aus in d.chunks_exact_mut(2) {
                        let v = stimme.get(i).copied().unwrap_or(0.0);
                        let film = spur.film.get(i).copied().unwrap_or([0.0; 2]);
                        for k in 0..2 {
                            aus[k] = (film[k] * laut + v).clamp(-1.0, 1.0);
                        }
                        i += 1;
                    }
                },
                move |e: cpal::Error| {
                    if fatal(&e) {
                        f.store(true, Relaxed)
                    }
                },
                None,
            )
            .and_then(|s| s.play().map(|_| s))
            .map_err(|e| format!("Wiedergabe über „{name}“: {e}"))?;
        Ok(Self { _stream: stream, anker, fehler })
    }

    pub fn defekt(&self) -> bool {
        self.fehler.load(Relaxed)
    }
    /// Zeitpunkt, an dem der Clip-Anfang zu hören war
    pub fn anfang(&self) -> Option<Instant> {
        median(&self.anker.lock().unwrap())
    }
    /// Aktuelle Clip-Position in Sekunden (None, solange noch kein Ton läuft)
    pub fn position(&self) -> Option<f64> {
        let a = self.anfang()?;
        Some(Instant::now().checked_duration_since(a).map_or(0.0, |d| d.as_secs_f64()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 44,1 kHz, Stereo, Stimme nur links, Mikrofon lief 0,3 s vor (bzw. 0,1 s nach) Videostart an
    #[test]
    fn zuschnitt_liegt_genau() {
        let rate = 44_100u32;
        let ton = |t: f64| {
            // Kurzer 1-kHz-Impuls bei Sekunde 1 des Videos
            let d = t - 1.0;
            ((d * 1000.0 * std::f64::consts::TAU).cos() * (-(d / 0.002).powi(2)).exp() * 0.5) as f32
        };
        for vorlauf in [0.3f64, -0.1] {
            let start = Instant::now() + Duration::from_secs(10);
            let anker = if vorlauf > 0.0 {
                start - Duration::from_secs_f64(vorlauf)
            } else {
                start + Duration::from_secs_f64(-vorlauf)
            };
            let daten = (0..rate * 3)
                .flat_map(|i| [ton(i as f64 / rate as f64 - vorlauf), 0.0])
                .collect();
            // Einzelne verspätete Rückrufe dürfen nichts verschieben
            let mut a = vec![anker; 20];
            a[3] += Duration::from_millis(15);
            let r = Rohaufnahme { daten, anker: a, rate, kanaele: 2 };
            let (x, aussetzer) = r.zuschneiden(start, 2 * RATE as usize).unwrap();
            assert_eq!(x.len(), 2 * RATE as usize);
            assert!(!aussetzer);
            let max = (0..x.len()).max_by(|&i, &j| x[i].total_cmp(&x[j])).unwrap() as i64;
            assert!((max - RATE as i64).abs() <= 1, "Impuls bei {max}");
            assert!((x[max as usize] - 0.5).abs() < 0.02);
        }
    }
}
