//! Projektordner: Clips finden, Takes und fertige Dateien verwalten, Einstellungen speichern.

use crate::dsp::{self, Klang, RATE};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct Clip {
    /// z. B. "T03_Anna"
    pub name: String,
    pub rolle: String,
    pub aufnahme: PathBuf,
    pub fuehrung: Option<PathBuf>,
    pub takes: Vec<u32>,
    pub fertig: bool,
}

impl Clip {
    pub fn status(&self) -> Status {
        match (self.fertig, self.takes.is_empty()) {
            (true, _) => Status::Fertig,
            (false, false) => Status::Aufgenommen,
            (false, true) => Status::Offen,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Zustand {
    pub klang: Klang,
    pub film_lautstaerke: f32,
    /// Clipname -> Stand der Arbeit
    pub clips: BTreeMap<String, Eintrag>,
}

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Offen,
    Aufgenommen,
    Fertig,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Eintrag {
    pub status: Status,
    /// Anzahl vorhandener Takes
    pub takes: usize,
    /// Take, aus dem die fertige Datei entstanden ist
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fertiger_take: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub datei: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fertig_am: Option<String>,
}

/// Gilt für das Programm, nicht für ein einzelnes Projekt
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Einstellungen {
    pub mikrofon: Option<String>,
    pub ausgabe: Option<String>,
    /// Zuletzt geöffnete Projektordner, neueste zuerst
    pub zuletzt: Vec<PathBuf>,
}

impl Einstellungen {
    fn pfad() -> Option<PathBuf> {
        let ordner = std::env::var_os("LIPPENTAKT_CONFIG")
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(std::env::var_os("APPDATA")?).join(crate::NAME)))?;
        Some(ordner.join("einstellungen.json"))
    }
    pub fn laden() -> Self {
        Self::pfad()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }
    pub fn speichern(&self) -> io::Result<()> {
        let Some(p) = Self::pfad() else { return Ok(()) };
        fs::create_dir_all(p.parent().unwrap())?;
        sicher_schreiben(&p, &serde_json::to_string_pretty(self)?)
    }
    pub fn merken(&mut self, ordner: &Path) {
        self.zuletzt.retain(|p| p != ordner);
        self.zuletzt.insert(0, ordner.to_path_buf());
        self.zuletzt.truncate(5);
    }
}

fn sicher_schreiben(ziel: &Path, text: &str) -> io::Result<()> {
    let mut tmp = ziel.as_os_str().to_owned();
    tmp.push(".tmp");
    fs::write(&tmp, text)?;
    fs::rename(tmp, ziel)
}

impl Default for Zustand {
    fn default() -> Self {
        Self {
            klang: Klang::default(),
            film_lautstaerke: 0.7,
            clips: BTreeMap::new(),
        }
    }
}

pub struct Projekt {
    pub ordner: PathBuf,
    /// Projektdatei, z. B. "Mein Film.lippentakt"
    pub datei: PathBuf,
    pub clips: Vec<Clip>,
    pub zustand: Zustand,
}

pub const ENDUNG: &str = "lippentakt";

/// Nimmt einen Projektordner oder eine Projektdatei und prüft, ob alles da ist.
pub fn pruefen(pfad: &Path) -> Result<PathBuf, String> {
    let ordner = if pfad.is_file() { pfad.parent().unwrap_or(pfad) } else { pfad };
    if !ordner.is_dir() {
        return Err(format!("Den Ordner gibt es nicht mehr:\n{}", ordner.display()));
    }
    let fehlt: Vec<_> =
        ["Aufnahme", "Fuehrung"].into_iter().filter(|n| !ordner.join(n).is_dir()).collect();
    if fehlt.is_empty() {
        return Ok(ordner.to_path_buf());
    }
    Err(format!("In „{}“ fehlt: {}", text(ordner.file_name()), fehlt.join(" und ")))
}

/// Vorhandene Projektdatei im Ordner oder der Name für eine neue
fn projektdatei(ordner: &Path) -> PathBuf {
    let mut da: Vec<_> = fs::read_dir(ordner)
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case(ENDUNG)))
        .collect();
    da.sort();
    let name = ordner.file_name().map_or("Projekt".into(), |n| n.to_string_lossy());
    da.into_iter().next().unwrap_or_else(|| ordner.join(format!("{name}.{ENDUNG}")))
}

/// Sortierschlüssel, der T9 vor T10 und T16 vor T16-1 einordnet
fn natuerlich(s: &str) -> Vec<(u64, char)> {
    let mut v = vec![];
    let mut zahl: Option<u64> = None;
    for c in s.chars() {
        if let Some(d) = c.to_digit(10) {
            zahl = Some(zahl.unwrap_or(0).saturating_mul(10).saturating_add(d as u64));
        } else {
            if let Some(z) = zahl.take() {
                v.push((z, '0'));
            }
            v.push((0, c));
        }
    }
    v.extend(zahl.map(|z| (z, '0')));
    v
}

fn unterordner(p: &Path) -> io::Result<Vec<PathBuf>> {
    let mut v: Vec<_> =
        fs::read_dir(p)?.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.is_dir()).collect();
    v.sort();
    Ok(v)
}

fn text(p: Option<&std::ffi::OsStr>) -> String {
    p.unwrap_or_default().to_string_lossy().into_owned()
}

impl Projekt {
    /// `pfad` ist der Projektordner oder eine Projektdatei darin.
    pub fn oeffnen(pfad: &Path) -> Result<Self, String> {
        let ordner = pruefen(pfad)?;
        let datei = if pfad.is_file() { pfad.to_path_buf() } else { projektdatei(&ordner) };
        let mut p = Self::laden(ordner, datei).map_err(|e| format!("Projekt lässt sich nicht lesen: {e}"))?;
        if p.clips.is_empty() {
            return Err("Im Ordner „Aufnahme“ liegen keine MP4-Videos.\nSie gehören in Unterordner, einen pro Rolle.".into());
        }
        fs::create_dir_all(p.ordner.join("record"))
            .and_then(|_| p.speichern())
            .map_err(|e| format!("Im Projektordner kann nicht gespeichert werden: {e}"))?;
        Ok(p)
    }

    pub fn name(&self) -> String {
        text(self.datei.file_stem())
    }

    fn laden(ordner: PathBuf, datei: PathBuf) -> io::Result<Self> {
        let zustand = match fs::read_to_string(&datei) {
            Ok(t) => serde_json::from_str(&t).unwrap_or_else(|_| {
                // Beschädigte Datei aufheben statt überschreiben
                let _ = fs::rename(&datei, datei.with_extension("lippentakt.defekt"));
                Zustand::default()
            }),
            Err(_) => Zustand::default(),
        };
        let mut p = Self { ordner, datei, clips: vec![], zustand };
        for dir in unterordner(&p.ordner.join("Aufnahme"))? {
            let rolle = text(dir.file_name());
            let mut clips = vec![];
            for e in fs::read_dir(&dir)?.flatten() {
                let pfad = e.path();
                if !pfad.extension().is_some_and(|x| x.eq_ignore_ascii_case("mp4")) {
                    continue;
                }
                let stamm = text(pfad.file_stem());
                let name = stamm.strip_suffix("_Aufnahme").unwrap_or(&stamm).to_string();
                let f = p.ordner.join("Fuehrung").join(&rolle).join(format!("{name}_Fuehrung.mp4"));
                let mut c = Clip {
                    fertig: p.fertig_pfad(&rolle, &name).is_file(),
                    fuehrung: f.is_file().then_some(f),
                    aufnahme: pfad,
                    takes: vec![],
                    rolle: rolle.clone(),
                    name,
                };
                c.takes = p.takes_suchen(&c);
                clips.push(c);
            }
            clips.sort_by_key(|c| natuerlich(&c.name));
            p.clips.extend(clips);
        }
        Ok(p)
    }

    pub fn speichern(&mut self) -> io::Result<()> {
        for c in &self.clips {
            let e = self.zustand.clips.entry(c.name.clone()).or_default();
            e.takes = c.takes.len();
            e.status = c.status();
            if !c.fertig {
                (e.fertiger_take, e.datei, e.fertig_am) = (None, None, None);
            }
        }
        sicher_schreiben(&self.datei, &serde_json::to_string_pretty(&self.zustand)?)
    }

    pub fn fertiger_take(&self, c: &Clip) -> Option<u32> {
        let t = self.zustand.clips.get(&c.name)?.fertiger_take?;
        (c.fertig && c.takes.contains(&t)).then_some(t)
    }

    pub fn als_fertig(&mut self, i: usize, take: u32) {
        let c = &mut self.clips[i];
        c.fertig = true;
        let e = self.zustand.clips.entry(c.name.clone()).or_default();
        e.fertiger_take = Some(take);
        e.datei = Some(format!("record/Fertig/{}/{}.wav", c.rolle, c.name));
        e.fertig_am = Some(chrono::Local::now().format("%Y-%m-%d %H:%M").to_string());
    }

    fn take_ordner(&self, c: &Clip) -> PathBuf {
        self.ordner.join("record").join("Takes").join(&c.rolle).join(&c.name)
    }
    pub fn take_pfad(&self, c: &Clip, nr: u32) -> PathBuf {
        self.take_ordner(c).join(format!("{}_Take{nr:02}.wav", c.name))
    }
    pub fn fertig_pfad(&self, rolle: &str, name: &str) -> PathBuf {
        self.ordner.join("record").join("Fertig").join(rolle).join(format!("{name}.wav"))
    }

    fn takes_suchen(&self, c: &Clip) -> Vec<u32> {
        let mut v: Vec<u32> = fs::read_dir(self.take_ordner(c))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let s = text(p.file_stem());
                let nr = s.strip_prefix(&c.name)?.strip_prefix("_Take")?.parse().ok()?;
                p.extension().is_some_and(|x| x == "wav").then_some(nr)
            })
            .collect();
        v.sort();
        v
    }

    /// Speichert die Rohaufnahme als neuen Take. Vorhandene Takes werden nie überschrieben.
    pub fn take_speichern(&mut self, i: usize, roh: &[f32]) -> Result<u32, String> {
        let c = &self.clips[i];
        let nr = self.takes_suchen(c).last().copied().unwrap_or(0) + 1;
        wav_schreiben(&self.take_pfad(c, nr), roh)?;
        self.clips[i].takes.push(nr);
        Ok(nr)
    }
}

pub fn exportieren(quelle: &Path, ziel: &Path, klang: &Klang) -> Result<(), String> {
    wav_schreiben(ziel, &dsp::bearbeiten(&wav_lesen(quelle)?, klang))
}

/// 48 kHz, 24 Bit, mono. Erst in eine Nebendatei, damit nie eine halbe Datei liegen bleibt.
pub fn wav_schreiben(pfad: &Path, x: &[f32]) -> Result<(), String> {
    let f = |e: &dyn std::fmt::Display| format!("{} konnte nicht gespeichert werden: {e}", pfad.display());
    if let Some(d) = pfad.parent() {
        fs::create_dir_all(d).map_err(|e| f(&e))?;
    }
    let tmp = pfad.with_extension("wav.tmp");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: RATE,
        bits_per_sample: 24,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(&tmp, spec).map_err(|e| f(&e))?;
    for s in x {
        w.write_sample((s.clamp(-1.0, 1.0) * 8_388_607.0).round() as i32).map_err(|e| f(&e))?;
    }
    w.finalize().map_err(|e| f(&e))?;
    fs::rename(&tmp, pfad).map_err(|e| f(&e))
}

pub fn wav_lesen(pfad: &Path) -> Result<Vec<f32>, String> {
    let f = |e: hound::Error| format!("{} konnte nicht gelesen werden: {e}", pfad.display());
    let r = hound::WavReader::open(pfad).map_err(f)?;
    r.into_samples::<i32>().map(|s| s.map(|v| v as f32 / 8_388_607.0).map_err(f)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sortierung() {
        let mut v = vec!["T32-1_C", "T10_C", "T32_C", "T9_C", "G01_C"];
        v.sort_by_key(|s| natuerlich(s));
        assert_eq!(v, ["G01_C", "T9_C", "T10_C", "T32-1_C", "T32_C"]);
    }

    #[test]
    fn ganzer_ablauf_auf_platte() {
        let d = std::env::temp_dir().join(format!("lippentakt-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("Aufnahme/Anna")).unwrap();
        fs::create_dir_all(d.join("Fuehrung/Anna")).unwrap();
        fs::write(d.join("Aufnahme/Anna/T03_Anna_Aufnahme.mp4"), "").unwrap();
        fs::write(d.join("Fuehrung/Anna/T03_Anna_Fuehrung.mp4"), "").unwrap();
        fs::write(d.join("Aufnahme/Anna/T04_Anna_Aufnahme.mp4"), "").unwrap();
        let mut p = Projekt::oeffnen(&d).unwrap();
        assert!(d.join("record").is_dir() && p.datei.is_file());
        assert_eq!(p.clips.len(), 2);
        assert!(p.clips[0].fuehrung.is_some() && p.clips[1].fuehrung.is_none());
        let roh = vec![0.25; 4800];
        assert_eq!(p.take_speichern(0, &roh), Ok(1));
        assert_eq!(p.take_speichern(0, &roh), Ok(2));
        let c = p.clips[0].clone();
        let ziel = p.fertig_pfad(&c.rolle, &c.name);
        exportieren(&p.take_pfad(&c, 1), &ziel, &Klang::default()).unwrap();
        assert!(ziel.starts_with(d.join("record")));
        assert_eq!(wav_lesen(&ziel).unwrap().len(), 4800);
        assert!((wav_lesen(&p.take_pfad(&c, 1)).unwrap()[9] - 0.25).abs() < 1e-5);
        p.als_fertig(0, 1);
        p.speichern().unwrap();
        // Über die Projektdatei öffnen, auch wenn sie umbenannt wurde
        let neu = d.join("Mein Film.lippentakt");
        fs::rename(&p.datei, &neu).unwrap();
        for pfad in [&neu, &d] {
            let q = Projekt::oeffnen(pfad).unwrap();
            assert_eq!((q.datei.clone(), q.name()), (neu.clone(), "Mein Film".to_string()));
            assert_eq!(q.clips[0].takes, [1, 2]);
            assert_eq!(q.fertiger_take(&q.clips[0]), Some(1));
            assert_eq!(q.zustand.clips["T03_Anna"].status, Status::Fertig);
            assert_eq!(q.zustand.clips["T04_Anna"].status, Status::Offen);
        }
        // Fertige Datei von Hand gelöscht: gilt wieder als aufgenommen
        fs::remove_file(&ziel).unwrap();
        assert_eq!(Projekt::oeffnen(&d).unwrap().zustand.clips["T03_Anna"].status, Status::Aufgenommen);
        // Beschädigte Projektdatei wird aufgehoben, Takes bleiben
        fs::write(&neu, "{kaputt").unwrap();
        assert_eq!(Projekt::oeffnen(&d).unwrap().clips[0].takes, [1, 2]);
        assert!(d.join("Mein Film.lippentakt.defekt").exists());
        fs::remove_dir_all(d.join("Fuehrung")).unwrap();
        assert!(Projekt::oeffnen(&d).err().unwrap().contains("fehlt: Fuehrung"));
        fs::remove_dir_all(d).unwrap();
    }
}
