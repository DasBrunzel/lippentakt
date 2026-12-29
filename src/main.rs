#![cfg_attr(not(test), windows_subsystem = "windows")]

mod audio;
mod design;
mod dsp;
mod oberflaeche;
mod player;
mod projekt;

use audio::{AtomicF32, Geraet, Mikrofon, Regler};
use design::*;
use eframe::egui::{self, Button, Color32, RichText, TextureHandle, vec2};
use oberflaeche::spitzen;
use player::{Ereignis, Modus, Player};
use projekt::{Einstellungen, Projekt};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::AtomicBool,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

pub const NAME: &str = "Lippentakt";
const HERSTELLER: &str = "no0bz production";
const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));

/// Auflösung der Wellenformen in Werten pro Sekunde
const WELLE_RATE: usize = 100;

fn main() -> eframe::Result {
    let optionen = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1500.0, 900.0])
            .with_min_inner_size([1180.0, 700.0])
            .with_icon(fenstersymbol()),
        ..Default::default()
    };
    eframe::run_native(
        NAME,
        optionen,
        Box::new(|cc| {
            design::einrichten(&cc.egui_ctx);
            let mut start = Start { konfig: Einstellungen::laden(), fehler: String::new() };
            // Projektordner oder Projektdatei als Argument („Öffnen mit …“)
            let app = std::env::args_os().nth(1).and_then(|p| start.oeffnen(Path::new(&p)));
            Ok(Box::new(match app {
                Some(a) => Fenster::Projekt(Box::new(a)),
                None => Fenster::Start(start),
            }))
        }),
    )
}

enum Fenster {
    Start(Start),
    Projekt(Box<App>),
}

impl eframe::App for Fenster {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        match self {
            Fenster::Projekt(a) => {
                a.ui(ui);
                if a.wechseln {
                    *self = Fenster::Start(Start { konfig: a.konfig.clone(), fehler: String::new() });
                }
            }
            Fenster::Start(s) => {
                if let Some(a) = s.ui(ui, frame) {
                    *self = Fenster::Projekt(Box::new(a));
                }
            }
        }
    }
}

/// Startseite: Projekt wählen
struct Start {
    konfig: Einstellungen,
    fehler: String,
}

impl Start {
    fn oeffnen(&mut self, pfad: &Path) -> Option<App> {
        if !player::ffmpeg_da() {
            self.fehler = "ffmpeg.exe und ffprobe.exe fehlen. Bitte das ganze ZIP entpacken\n\
                           und Lippentakt aus dem entpackten Ordner starten."
                .into();
            return None;
        }
        match Projekt::oeffnen(pfad) {
            Ok(p) => {
                self.konfig.merken(&p.ordner);
                let _ = self.konfig.speichern(); // nur Komfort, kein Grund abzubrechen
                Some(App::neu(p, self.konfig.clone()))
            }
            Err(e) => {
                self.fehler = e;
                None
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame) -> Option<App> {
        let mut wahl: Option<PathBuf> = None;
        egui::Panel::bottom("fuss").show_separator_line(false).show(ui, |ui| {
            ui.vertical_centered(|ui| ui.label(RichText::new(format!("{VERSION}  ·  {HERSTELLER}")).color(GRAU)));
            ui.add_space(8.0);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.14);
                let (platz, _) = ui.allocate_exact_size(vec2(90.0, 80.0), egui::Sense::hover());
                marke(ui, platz.center(), 72.0);
                ui.label(RichText::new(NAME).font(fett(50.0)));
                ui.label(RichText::new("Synchronaufnahmen, einfach gemacht").size(18.0).color(GRAU));
                ui.add_space(36.0);
                if ui.add(gross("Projektordner wählen", AMBER, Color32::BLACK)).clicked() {
                    wahl = rfd::FileDialog::new()
                        .set_title("Projektordner mit „Aufnahme“ und „Fuehrung“ wählen")
                        .set_parent(frame)
                        .pick_folder();
                }
                if ui.add(gross("Projektdatei öffnen", KARTE2, TEXT)).clicked() {
                    wahl = rfd::FileDialog::new()
                        .set_title("Projektdatei öffnen")
                        .add_filter("Projektdatei", &[projekt::ENDUNG])
                        .set_parent(frame)
                        .pick_file();
                }
                if !self.fehler.is_empty() {
                    ui.add_space(12.0);
                    ui.label(RichText::new(&self.fehler).color(ROT).size(17.0));
                }
                if !self.konfig.zuletzt.is_empty() {
                    ui.add_space(28.0);
                    ui.label(RichText::new("Zuletzt geöffnet").color(GRAU));
                    for p in &self.konfig.zuletzt {
                        let name = p.file_name().unwrap_or(p.as_os_str()).to_string_lossy();
                        if ui.button(name).on_hover_text(p.display().to_string()).clicked() {
                            wahl = Some(p.clone());
                        }
                    }
                }
            });
        });
        wahl.and_then(|p| self.oeffnen(&p))
    }
}

type ExportErgebnis = Vec<(usize, u32, Result<(), String>)>;

struct App {
    projekt: Projekt,
    clip: usize,
    /// Filter in der Liste
    rolle: Option<String>,
    take: Option<u32>,
    player: Option<Player>,
    textur: Option<TextureHandle>,
    mikrofon: Option<Mikrofon>,
    mikros: Vec<Geraet>,
    ausgaben: Vec<Geraet>,
    regler: Arc<Regler>,
    pegel: [f32; 2],
    /// Gehaltene Spitzen und ihr Alter in Sekunden
    spitze: [f32; 2],
    spitze_alter: f32,
    /// Restzeit der Übersteuerungs-Warnung in Sekunden
    uebersteuert: f32,
    meldung: (String, Color32),
    export: Option<Receiver<ExportErgebnis>>,
    scrollen: bool,
    ungespeichert: bool,
    konfig: Einstellungen,
    /// Zurück zur Startseite
    wechseln: bool,
    /// Klang wurde verändert, Wellenform und Wiedergabe müssen nachziehen
    klang_neu: bool,
    welle_fuehrung: Vec<f32>,
    welle_take: Vec<f32>,
    welle_live: Vec<f32>,
    wellen: (Sender<Welle>, Receiver<Welle>),
    /// Auftragsnummern: Ergebnisse älterer Aufträge werden verworfen
    auftrag: [u64; 2],
}

/// Berechnete Wellenform: Spur (0 = Führung, 1 = Take), Auftragsnummer, Spitzenwerte
type Welle = (usize, u64, Vec<f32>);

impl App {
    fn neu(projekt: Projekt, konfig: Einstellungen) -> Self {
        let mut app = App {
            regler: Arc::new(Regler {
                film: AtomicF32::neu(projekt.zustand.film_lautstaerke),
                original: AtomicBool::new(false),
            }),
            clip: projekt.clips.iter().position(|c| !c.fertig).unwrap_or(0),
            projekt,
            rolle: None,
            take: None,
            player: None,
            textur: None,
            mikrofon: None,
            mikros: vec![],
            ausgaben: vec![],
            pegel: [0.0; 2],
            spitze: [0.0; 2],
            spitze_alter: 0.0,
            uebersteuert: 0.0,
            meldung: (String::new(), GRAU),
            export: None,
            scrollen: true,
            ungespeichert: false,
            konfig,
            wechseln: false,
            klang_neu: false,
            welle_fuehrung: vec![],
            welle_take: vec![],
            welle_live: vec![],
            wellen: channel(),
            auftrag: [0; 2],
        };
        app.geraete_neu();
        app.waehle(app.clip);
        app
    }

    // ---------- Aktionen ----------

    fn sage(&mut self, text: impl Into<String>, farbe: Color32) {
        self.meldung = (text.into(), farbe);
    }

    fn geraete_neu(&mut self) {
        self.mikros = audio::geraete(true);
        self.ausgaben = audio::geraete(false);
        self.mikrofon = None; // altes Gerät zuerst freigeben
        match Mikrofon::oeffnen(self.konfig.mikrofon.as_deref()) {
            Ok(m) => self.mikrofon = Some(m),
            Err(e) => self.sage(e, ROT),
        }
    }

    fn speichern(&mut self) {
        self.ungespeichert = false;
        if let Err(e) = self.projekt.speichern() {
            self.sage(format!("Einstellungen nicht gespeichert: {e}"), ROT);
        }
    }

    fn nimmt_auf(&self) -> bool {
        self.player.as_ref().is_some_and(|p| p.modus == Modus::Aufnahme)
    }

    fn waehle(&mut self, i: usize) {
        self.stopp();
        self.clip = i;
        self.textur = None;
        let c = &self.projekt.clips[i];
        let take = self.projekt.fertiger_take(c).or(c.takes.last().copied());
        self.scrollen = true;
        self.take_waehlen(take);
        self.welle_fuehrung.clear();
        let video = c_video(&self.projekt.clips[i]);
        self.welle_rechnen(0, move || {
            let x = player::ton(&video).unwrap_or_default();
            spitzen(x.iter().map(|s| s[0].abs().max(s[1].abs())))
        });
    }

    fn take_waehlen(&mut self, take: Option<u32>) {
        self.take = take;
        self.welle_take.clear();
        self.take_welle_laden();
    }

    /// Zeigt den Take so, wie er bearbeitet klingt
    fn take_welle_laden(&mut self) {
        self.auftrag[1] += 1;
        let Some(t) = self.take else { return };
        let pfad = self.projekt.take_pfad(&self.projekt.clips[self.clip], t);
        let klang = self.projekt.zustand.klang.clone();
        self.welle_rechnen(1, move || {
            let x = projekt::wav_lesen(&pfad).unwrap_or_default();
            spitzen(dsp::bearbeiten(&x, &klang).into_iter())
        });
    }

    fn welle_rechnen(&mut self, spur: usize, f: impl FnOnce() -> Vec<f32> + Send + 'static) {
        self.auftrag[spur] += 1;
        let (nr, tx) = (self.auftrag[spur], self.wellen.0.clone());
        thread::spawn(move || {
            let _ = tx.send((spur, nr, f()));
        });
    }

    fn wellen_abholen(&mut self) {
        while let Ok((spur, nr, w)) = self.wellen.1.try_recv() {
            if nr == self.auftrag[spur] {
                *[&mut self.welle_fuehrung, &mut self.welle_take][spur] = w;
            }
        }
    }

    /// Länge des Clips in Sekunden, 0 solange unbekannt
    fn dauer(&self) -> f64 {
        let p = self.player.as_ref().map_or(0.0, |p| p.dauer());
        if p > 0.0 { p } else { self.welle_fuehrung.len() as f64 / WELLE_RATE as f64 }
    }

    fn sichtbar(&self) -> Vec<usize> {
        (0..self.projekt.clips.len())
            .filter(|&i| self.rolle.as_ref().is_none_or(|r| *r == self.projekt.clips[i].rolle))
            .collect()
    }

    fn weiter(&mut self, schritt: isize) {
        let v = self.sichtbar();
        let hier = v.iter().position(|&i| i == self.clip).unwrap_or(0) as isize;
        if let Some(&i) = usize::try_from(hier + schritt).ok().and_then(|n| v.get(n)) {
            self.waehle(i);
        }
    }

    fn abspielen(&mut self, modus: Modus) {
        self.stopp();
        let c = &self.projekt.clips[self.clip];
        let video = match modus {
            Modus::Fuehrung => c.fuehrung.clone(),
            _ => Some(c.aufnahme.clone()),
        };
        let Some(video) = video else {
            return self.sage("Zu diesem Clip gibt es kein Führungsvideo.", AMBER);
        };
        let take = match modus {
            Modus::Anhoeren(t) => {
                Some((self.projekt.take_pfad(c, t), self.projekt.zustand.klang.clone()))
            }
            _ => None,
        };
        if modus == Modus::Aufnahme && self.mikrofon.is_none() {
            return self.sage("Kein Mikrofon bereit. Bitte im Menü Audio eines auswählen.", ROT);
        }
        self.meldung.0.clear();
        self.welle_live.clear();
        let geraet = self.konfig.ausgabe.clone();
        self.player = Some(Player::starten(modus, self.clip, video, take, geraet, self.regler.clone()));
    }

    fn stopp(&mut self) {
        if self.nimmt_auf() {
            if let Some(m) = &self.mikrofon {
                m.aufnahme_beenden();
            }
            self.sage("Aufnahme abgebrochen, nichts gespeichert.", AMBER);
        }
        self.player = None;
    }

    fn leertaste(&mut self) {
        if self.player.is_some() {
            self.stopp();
        } else if let Some(t) = self.take {
            self.abspielen(Modus::Anhoeren(t));
        } else {
            self.abspielen(Modus::Fuehrung);
        }
    }

    fn aufnahme_fertig(&mut self) {
        let Some(p) = self.player.take() else { return };
        let ergebnis = self
            .mikrofon
            .as_ref()
            .and_then(|m| m.aufnahme_beenden())
            .ok_or_else(|| "Das Mikrofon war weg.".to_string())
            .and_then(|r| p.zuschneiden(r))
            .and_then(|(x, aussetzer)| {
                let spitze = x.iter().fold(0f32, |m, s| m.max(s.abs()));
                Ok((self.projekt.take_speichern(p.clip, &x)?, spitze, aussetzer))
            });
        match ergebnis {
            Err(e) => self.sage(format!("Aufnahme fehlgeschlagen: {e}"), ROT),
            Ok((nr, spitze, aussetzer)) => {
                self.take_waehlen(Some(nr));
                let (hinweis, farbe) = if spitze >= 0.99 {
                    (" Achtung: übersteuert! Mikrofon leiser drehen.", ROT)
                } else if spitze < 0.01 {
                    (" Achtung: fast nichts zu hören. Mikrofon prüfen.", ROT)
                } else if aussetzer {
                    (" Achtung: Der Ton hatte Aussetzer, bitte genau anhören.", AMBER)
                } else {
                    ("", GRUEN)
                };
                self.speichern(); // vor der Meldung, damit ein Fehler darin nicht untergeht
                self.sage(format!("Take {nr} gespeichert.{hinweis}"), farbe);
            }
        }
    }

    fn exportieren(&mut self, auftraege: Vec<(usize, u32)>) {
        if self.export.is_some() || auftraege.is_empty() {
            return;
        }
        let klang = self.projekt.zustand.klang.clone();
        let jobs: Vec<_> = auftraege
            .into_iter()
            .map(|(i, t)| {
                let c = &self.projekt.clips[i];
                (i, t, self.projekt.take_pfad(c, t), self.projekt.fertig_pfad(&c.rolle, &c.name))
            })
            .collect();
        let (tx, rx) = channel();
        thread::spawn(move || {
            let erg = jobs
                .into_iter()
                .map(|(i, t, von, nach)| (i, t, projekt::exportieren(&von, &nach, &klang)))
                .collect();
            let _ = tx.send(erg);
        });
        self.export = Some(rx);
        self.sage("Wird gespeichert …", GRAU);
    }

    fn passt(&mut self) {
        if let Some(t) = self.take {
            self.stopp();
            self.exportieren(vec![(self.clip, t)]);
        }
    }

    fn export_abholen(&mut self) {
        let Some(erg) = self.export.as_ref().and_then(|r| r.try_recv().ok()) else { return };
        self.export = None;
        let anzahl = erg.len();
        let mut fehler = None;
        for (i, t, r) in erg {
            match r {
                Ok(()) => {
                    self.projekt.als_fertig(i, t);
                    let c = &self.projekt.clips[i];
                    if anzahl == 1 {
                        let text = format!("Fertig: record/Fertig/{}/{}.wav", c.rolle, c.name);
                        self.sage(text, GRUEN);
                    }
                }
                Err(e) => fehler = Some(e),
            }
        }
        if let Some(e) = fehler {
            self.sage(e, ROT);
        } else if anzahl > 1 {
            self.sage(format!("{anzahl} fertige Clips neu gespeichert."), GRUEN);
        }
        self.speichern();
    }

    fn takt(&mut self, ctx: &egui::Context) {
        let dt = ctx.input(|i| i.stable_dt).min(0.2);
        self.uebersteuert = (self.uebersteuert - dt).max(0.0);
        if let Some(m) = &self.mikrofon {
            let p = m.pegel();
            if p[0].max(p[1]) >= 0.99 {
                self.uebersteuert = 2.0;
            }
            self.spitze_alter += dt;
            if self.spitze_alter > 1.5 {
                self.spitze = [0.0; 2];
            }
            for k in 0..2 {
                self.pegel[k] = p[k].max(self.pegel[k] * (-dt * 5.0).exp());
                if p[k] >= self.spitze[k] {
                    self.spitze[k] = p[k];
                    self.spitze_alter = 0.0;
                }
            }
            // Live-Wellenform während der Aufnahme
            let pos = self.player.as_ref().filter(|p| p.modus == Modus::Aufnahme).and_then(|p| p.position());
            if let Some(pos) = pos {
                let n = (pos.min(self.dauer()) * WELLE_RATE as f64) as usize;
                self.welle_live.resize(n.max(self.welle_live.len()), p[0].max(p[1]));
            }
            if m.defekt() {
                self.stopp();
                self.mikrofon = None;
                self.pegel = [0.0; 2];
                self.sage("Das Mikrofon wurde getrennt. Bitte im Menü Audio neu auswählen.", ROT);
            }
        }
        let Some(p) = &mut self.player else { return };
        let textur = &mut self.textur;
        let r = p.schritt(self.mikrofon.as_ref(), |bild| match textur {
            Some(t) => t.set(bild, egui::TextureOptions::LINEAR),
            None => *textur = Some(ctx.load_texture("video", bild, egui::TextureOptions::LINEAR)),
        });
        match r {
            Ok(Ereignis::Laeuft) => {}
            Ok(Ereignis::Fertig) if self.nimmt_auf() => self.aufnahme_fertig(),
            Ok(Ereignis::Fertig) => self.player = None,
            Err(e) => {
                self.stopp();
                self.sage(e, ROT);
            }
        }
    }

    fn gate_messen(&mut self) {
        let Some(t) = self.take else { return };
        let pfad = self.projekt.take_pfad(&self.projekt.clips[self.clip], t);
        match projekt::wav_lesen(&pfad).map(|x| dsp::gate_vorschlag(&x)) {
            Ok(Some(db)) => {
                self.projekt.zustand.klang.gate_db = db;
                self.projekt.zustand.klang.gate_an = true;
                self.sage(format!("Noise Gate steht jetzt auf {db} dB."), GRUEN);
            }
            Ok(None) => self.sage("In diesem Take sind Stimme und Rauschen nicht klar zu trennen.", AMBER),
            Err(e) => self.sage(e, ROT),
        }
    }
}

/// Führungsvideo, ersatzweise das Aufnahmevideo
fn c_video(c: &projekt::Clip) -> PathBuf {
    c.fuehrung.clone().unwrap_or_else(|| c.aufnahme.clone())
}

fn gross(text: &str, farbe: Color32, schrift: Color32) -> Button<'static> {
    Button::new(RichText::new(text).size(19.0).color(schrift)).fill(farbe).min_size(vec2(320.0, 52.0))
}
