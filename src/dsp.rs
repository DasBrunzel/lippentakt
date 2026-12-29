//! Klangbearbeitung der Stimme: Trittschallfilter, Rauschentfernung, Noise Gate,
//! Compressor, Lautstärke-Angleich und Limiter. Alles läuft nach der Aufnahme auf der
//! Rohdatei, deshalb lässt sich jede Einstellung nachträglich ändern.

use nnnoiseless::DenoiseState;
use serde::{Deserialize, Serialize};

pub const RATE: u32 = 48_000;
const SR: f32 = RATE as f32;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Klang {
    pub rauschen_an: bool,
    /// 0..=100 %
    pub rauschen: f32,
    pub gate_an: bool,
    /// Schwelle in dBFS (Spitzenpegel)
    pub gate_db: f32,
    pub comp_an: bool,
    /// 0..=100 %
    pub comp: f32,
    pub angleichen: bool,
    pub gain_db: f32,
    /// Positiv = Stimme später, negativ = früher
    pub versatz_ms: f32,
}

impl Default for Klang {
    fn default() -> Self {
        Self {
            rauschen_an: true,
            rauschen: 80.0,
            gate_an: true,
            gate_db: -45.0,
            comp_an: true,
            comp: 40.0,
            angleichen: true,
            gain_db: 0.0,
            versatz_ms: 0.0,
        }
    }
}

pub fn db(x: f32) -> f32 {
    20.0 * x.max(1e-6).log10()
}
pub fn lin(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}
/// Glättungsfaktor für eine Zeitkonstante
fn koeff(ms: f32) -> f32 {
    (-1.0 / (SR * ms / 1000.0)).exp()
}

pub fn bearbeiten(roh: &[f32], k: &Klang) -> Vec<f32> {
    let gefiltert = hochpass(roh, 80.0);
    let mut x = if k.rauschen_an {
        entrauschen(&gefiltert, k.rauschen / 100.0)
    } else {
        gefiltert.clone()
    };
    if k.gate_an {
        // Das Gate misst das ungefilterte Mikrofonsignal, damit die Schwelle
        // zur Pegelanzeige passt.
        for (s, g) in x.iter_mut().zip(gate_kurve(&gefiltert, k.gate_db)) {
            *s *= g;
        }
    }
    if k.comp_an {
        compressor(&mut x, k.comp / 100.0);
    }
    let mut gain = k.gain_db;
    if k.angleichen {
        gain += angleich_db(&x);
    }
    let g = lin(gain);
    x.iter_mut().for_each(|s| *s *= g);
    limiter(&mut x, lin(-1.0));
    verschieben(&x, (k.versatz_ms / 1000.0 * SR).round() as i64)
}

/// Butterworth-Hochpass 2. Ordnung
fn hochpass(x: &[f32], freq: f32) -> Vec<f32> {
    let w = std::f32::consts::TAU * freq / SR;
    let (sin, cos) = w.sin_cos();
    let alpha = sin / std::f32::consts::SQRT_2;
    let a0 = 1.0 + alpha;
    let (b0, b1, b2) = ((1.0 + cos) / 2.0 / a0, -(1.0 + cos) / a0, (1.0 + cos) / 2.0 / a0);
    let (a1, a2) = (-2.0 * cos / a0, (1.0 - alpha) / a0);
    let (mut z1, mut z2) = (0.0, 0.0);
    x.iter()
        .map(|&s| {
            let y = b0 * s + z1;
            z1 = b1 * s - a1 * y + z2;
            z2 = b2 * s - a2 * y;
            y
        })
        .collect()
}

/// RNNoise. Die Verzögerung von einem Block wird ausgeglichen, damit die Lippen passen.
fn entrauschen(x: &[f32], anteil: f32) -> Vec<f32> {
    const F: usize = DenoiseState::FRAME_SIZE;
    let mut st = DenoiseState::new();
    let mut nass = Vec::with_capacity(x.len() + 2 * F);
    let (mut ein, mut aus) = ([0f32; F], [0f32; F]);
    let bloecke = x.len().div_ceil(F) + 1;
    for b in 0..bloecke {
        for (i, e) in ein.iter_mut().enumerate() {
            *e = x.get(b * F + i).copied().unwrap_or(0.0) * 32767.0;
        }
        st.process_frame(&mut aus, &ein);
        if b > 0 {
            nass.extend(aus.iter().map(|s| s / 32767.0));
        }
    }
    x.iter().zip(nass).map(|(t, n)| t + (n - t) * anteil).collect()
}

/// Verstärkungskurve des Gates: öffnet 15 ms vor dem Wort, damit Anlaute nicht fehlen,
/// hält 200 ms und schließt dann weich.
fn gate_kurve(x: &[f32], schwelle_db: f32) -> Vec<f32> {
    const BODEN: f32 = 0.01; // -40 dB
    let auf = lin(schwelle_db);
    let zu = lin(schwelle_db - 5.0);
    let halten = (0.200 * SR) as usize;
    let vorlauf = (0.015 * SR) as usize;
    let fall = koeff(20.0);
    let (mut env, mut offen, mut rest) = (0f32, false, 0usize);
    let maske: Vec<bool> = x
        .iter()
        .map(|s| {
            env = s.abs().max(env * fall);
            if env > auf {
                offen = true;
            }
            if env > zu && offen {
                rest = halten;
            } else if rest > 0 {
                rest -= 1;
            } else {
                offen = false;
            }
            offen
        })
        .collect();
    let (an, ab) = (koeff(3.0), koeff(60.0));
    let mut g = BODEN;
    (0..x.len())
        .map(|i| {
            let ziel = if maske[(i + vorlauf).min(x.len() - 1)] { 1.0 } else { BODEN };
            let c = if ziel > g { an } else { ab };
            g = ziel + (g - ziel) * c;
            g
        })
        .collect()
}

fn compressor(x: &mut [f32], staerke: f32) {
    let schwelle = -14.0 - 16.0 * staerke;
    let ratio = 1.0 + 5.0 * staerke;
    let knie = 8.0;
    let (an, ab) = (koeff(5.0), koeff(120.0));
    let mut red = 0f32;
    for s in x.iter_mut() {
        let ueber = db(s.abs()) - schwelle;
        let steil = 1.0 - 1.0 / ratio;
        let ziel = if ueber <= -knie / 2.0 {
            0.0
        } else if ueber < knie / 2.0 {
            steil * (ueber + knie / 2.0).powi(2) / (2.0 * knie)
        } else {
            steil * ueber
        };
        let c = if ziel > red { an } else { ab };
        red = ziel + (red - ziel) * c;
        *s *= lin(-red);
    }
}

/// Verstärkung, die die gesprochenen Stellen auf -20 dBFS RMS bringt.
fn angleich_db(x: &[f32]) -> f32 {
    let mut p: Vec<f32> = x
        .chunks((0.05 * SR) as usize)
        .map(|c| c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32)
        .collect();
    p.sort_by(|a, b| b.total_cmp(a));
    let Some(&laut) = p.get(p.len() / 20) else { return 0.0 };
    // Nur Blöcke, die höchstens 20 dB unter den lautesten liegen, zählen als Sprache.
    let sprache: Vec<f32> = p.into_iter().filter(|&v| v > laut * 0.01).collect();
    if laut < 1e-7 || sprache.is_empty() {
        return 0.0; // Stille nicht hochziehen
    }
    let rms = (sprache.iter().sum::<f32>() / sprache.len() as f32).sqrt();
    (-20.0 - db(rms)).clamp(-20.0, 30.0)
}

/// Limiter mit 4 ms Vorausschau
fn limiter(x: &mut [f32], decke: f32) {
    let n = (0.004 * SR) as usize;
    let noetig: Vec<f32> = x.iter().map(|s| (decke / s.abs().max(1e-9)).min(1.0)).collect();
    if noetig.iter().all(|&g| g >= 1.0) {
        return;
    }
    // Gleitendes Minimum über [i, i+n], danach Mittelwert über [i-n, i]: nie über der Decke.
    let mut dq = std::collections::VecDeque::new();
    let mut minimum = vec![1f32; x.len()];
    for i in (0..x.len()).rev() {
        while dq.back().is_some_and(|&j: &usize| noetig[j] >= noetig[i]) {
            dq.pop_back();
        }
        dq.push_back(i);
        while dq.front().is_some_and(|&j| j > i + n) {
            dq.pop_front();
        }
        minimum[i] = noetig[dq[0]];
    }
    let ab = koeff(80.0);
    let mut g = 1f32;
    for m in minimum.iter_mut() {
        g = m.min(1.0 + (g - 1.0) * ab);
        *m = g;
    }
    let mut summe = (n + 1) as f64 * minimum.first().copied().unwrap_or(1.0) as f64;
    for i in 0..x.len() {
        summe += minimum[i] as f64 - minimum[i.saturating_sub(n + 1)] as f64;
        x[i] = (x[i] * (summe / (n + 1) as f64) as f32).clamp(-decke, decke);
    }
}

fn verschieben(x: &[f32], um: i64) -> Vec<f32> {
    (0..x.len() as i64)
        .map(|i| usize::try_from(i - um).ok().and_then(|j| x.get(j)).copied().unwrap_or(0.0))
        .collect()
}

/// Schlägt eine Gate-Schwelle vor: knapp über dem Grundrauschen der ruhigen Stellen.
pub fn gate_vorschlag(roh: &[f32]) -> Option<f32> {
    let x = hochpass(roh, 80.0);
    let mut p: Vec<f32> = x
        .chunks((0.02 * SR) as usize)
        .map(|c| db(c.iter().fold(0f32, |m, s| m.max(s.abs()))))
        .collect();
    if p.len() < 50 {
        return None;
    }
    p.sort_by(f32::total_cmp);
    let rauschen = p[p.len() / 5];
    let sprache = p[p.len() * 95 / 100];
    if sprache - rauschen < 15.0 {
        return None; // keine klare Trennung zwischen Stimme und Rauschen
    }
    Some((rauschen + 10.0).min(sprache - 12.0).clamp(-60.0, -20.0).round())
}

/// Bandbegrenzte Ratenwandlung (gefensterter Sinc) für Mikrofone, die nicht mit 48 kHz laufen.
pub fn resample(x: &[f32], von: f64, nach: f64) -> Vec<f32> {
    if (von - nach).abs() < 1e-6 {
        return x.to_vec();
    }
    let schritt = von / nach;
    let fc = (nach / von).min(1.0) * 0.95;
    let halb = (24.0 / fc).ceil();
    (0..(x.len() as f64 / schritt) as usize)
        .map(|i| {
            let t = i as f64 * schritt;
            let (a, b) = ((t - halb).ceil().max(0.0) as usize, (t + halb) as usize);
            (a..=b.min(x.len().saturating_sub(1)))
                .map(|j| {
                    let d = j as f64 - t;
                    let p = std::f64::consts::PI * d * fc;
                    let sinc = if p.abs() < 1e-9 { 1.0 } else { p.sin() / p };
                    let fenster = 0.5 + 0.5 * (std::f64::consts::PI * d / halb).cos();
                    x[j] as f64 * sinc * fenster * fc
                })
                .sum::<f64>() as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rausch(n: usize, amp: f32) -> Vec<f32> {
        let mut z = 12345u32;
        (0..n)
            .map(|_| {
                z = z.wrapping_mul(1664525).wrapping_add(1013904223);
                (z as f32 / u32::MAX as f32 * 2.0 - 1.0) * amp
            })
            .collect()
    }
    fn rms_db(x: &[f32]) -> f32 {
        db((x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt())
    }
    /// Stimmähnliches Signal: Grundton mit Obertönen, zwischen 1 s und 2 s aktiv
    fn stimme(amp: f32) -> Vec<f32> {
        (0..144_000)
            .map(|i| {
                let t = i as f32 / SR;
                if !(1.0..2.0).contains(&t) {
                    return 0.0;
                }
                let f = 140.0 + 15.0 * (t * 9.0).sin();
                (1..12).map(|h| (std::f32::consts::TAU * f * h as f32 * t).sin() / h as f32).sum::<f32>()
                    * amp
                    * (0.6 + 0.4 * (t * 25.0).sin())
            })
            .collect()
    }
    fn beste_verschiebung(a: &[f32], b: &[f32], max: i64) -> i64 {
        (-max..=max)
            .max_by(|&p, &q| {
                let k = |v: i64| -> f32 {
                    (50_000..90_000).map(|i| a[i] * b[(i as i64 + v) as usize]).sum()
                };
                k(p).total_cmp(&k(q))
            })
            .unwrap()
    }

    #[test]
    fn entrauschen_bleibt_synchron() {
        let x = stimme(0.2);
        let y = entrauschen(&x, 1.0);
        assert_eq!(x.len(), y.len());
        let v = beste_verschiebung(&x, &y, 1000);
        assert!(v.abs() <= 48, "Versatz {v} Samples");
    }

    #[test]
    fn rauschen_in_pausen_verschwindet() {
        let mut x = stimme(0.2);
        for (s, r) in x.iter_mut().zip(rausch(144_000, 0.004)) {
            *s += r;
        }
        let k = Klang { angleichen: false, ..Default::default() };
        let y = bearbeiten(&x, &k);
        let (vor, nach) = (rms_db(&x[24_000..43_000]), rms_db(&y[24_000..43_000]));
        assert!(nach < vor - 30.0, "Pause: {vor} -> {nach}");
        assert!(rms_db(&y[55_000..90_000]) > rms_db(&x[55_000..90_000]) - 12.0);
    }

    #[test]
    fn compressor_verkleinert_dynamik() {
        let ton = |a: f32| (0..48_000).map(|i| (i as f32 * 0.05).sin() * a).collect::<Vec<_>>();
        let (mut laut, mut leise) = (ton(0.8), ton(0.05));
        compressor(&mut laut, 0.5);
        compressor(&mut leise, 0.5);
        let vorher = db(0.8) - db(0.05);
        let nachher = rms_db(&laut[24_000..]) - rms_db(&leise[24_000..]);
        assert!(nachher < vorher - 6.0, "{vorher} -> {nachher}");
    }

    #[test]
    fn nie_ueber_der_decke_und_stille_bleibt_still() {
        let k = Klang { gain_db: 24.0, ..Default::default() };
        let y = bearbeiten(&stimme(0.5), &k);
        assert!(y.iter().all(|s| s.abs() <= lin(-1.0) + 1e-6));
        assert!(bearbeiten(&vec![0.0; 48_000], &k).iter().all(|s| s.abs() < 1e-4));
        assert!(bearbeiten(&[], &k).is_empty());
    }

    #[test]
    fn angleich_trifft_ziel() {
        let k = Klang { rauschen_an: false, comp_an: false, gate_an: false, ..Default::default() };
        for amp in [0.02, 0.2] {
            let y = bearbeiten(&stimme(amp), &k);
            assert!((rms_db(&y[50_000..94_000]) + 20.0).abs() < 2.5, "{}", rms_db(&y[50_000..94_000]));
        }
    }

    #[test]
    fn gate_vorschlag_liegt_zwischen_rauschen_und_stimme() {
        let mut x = stimme(0.2);
        for (s, r) in x.iter_mut().zip(rausch(144_000, 0.003)) {
            *s += r;
        }
        let v = gate_vorschlag(&x).unwrap();
        assert!(v > db(0.003) && v < db(0.2), "{v}");
        assert_eq!(gate_vorschlag(&rausch(144_000, 0.003)), None);
    }

    #[test]
    fn resample_haelt_tonhoehe_und_laenge() {
        let x: Vec<f32> = (0..44_100).map(|i| (std::f32::consts::TAU * 1000.0 * i as f32 / 44_100.0).sin()).collect();
        let y = resample(&x, 44_100.0, 48_000.0);
        assert!((y.len() as i64 - 48_000).abs() <= 1);
        for i in 5_000..40_000 {
            let soll = (std::f32::consts::TAU * 1000.0 * i as f32 / SR).sin();
            assert!((y[i] - soll).abs() < 0.02, "{i}: {} {soll}", y[i]);
        }
    }

    #[test]
    fn versatz_richtung() {
        assert_eq!(verschieben(&[1.0, 2.0, 3.0], 1), [0.0, 1.0, 2.0]);
        assert_eq!(verschieben(&[1.0, 2.0, 3.0], -1), [2.0, 3.0, 0.0]);
    }
}
