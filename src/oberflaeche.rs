//! Das Projektfenster: Clips links, Video und Timeline in der Mitte, Stimme rechts.

use crate::{
    App, HERSTELLER, NAME, VERSION,
    audio::Geraet,
    design::*,
    dsp,
    player::Modus,
    projekt::Status,
};
use eframe::egui::{
    self, Align, Align2, Button, Color32, Key, Layout, Rect, RichText, ScrollArea, Sense, Slider, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use std::sync::atomic::Ordering::Relaxed;

const ABSTAND: f32 = 14.0;
const PEGEL_UNTEN: f32 = -60.0;

impl App {
    pub fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.export_abholen();
        self.wellen_abholen();
        self.takt(&ctx);
        self.tasten(&ctx);
        let klang_vorher = self.projekt.zustand.klang.clone();
        let konfig_vorher = self.konfig.clone();

        let leiste = egui::Frame::new().fill(LEISTE).inner_margin(egui::Margin::symmetric(14, 5));
        egui::Panel::top("menue").frame(leiste).show(ui, |ui| self.menue(ui));
        egui::Panel::bottom("status").frame(leiste).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{NAME} {VERSION} · {HERSTELLER}")).small().color(GRAU));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let text = match &self.mikrofon {
                        Some(m) => format!("Mikrofon {} kHz · Datei 48 kHz, 24 Bit", m.rate as f32 / 1000.0),
                        None => "Kein Mikrofon".into(),
                    };
                    ui.label(RichText::new(text).small().color(GRAU));
                });
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(GRUND).inner_margin(ABSTAND)).show(ui, |ui| {
            let r = ui.max_rect();
            let links = Rect::from_min_size(r.min, vec2(272.0, r.height()));
            let rechts = Rect::from_min_max(pos2(r.right() - 288.0, r.top()), r.max);
            let mitte = Rect::from_min_max(
                pos2(links.right() + ABSTAND, r.top()),
                pos2(rechts.left() - ABSTAND, r.bottom()),
            );
            let knoepfe = Rect::from_min_max(pos2(mitte.left(), mitte.bottom() - 72.0), mitte.max);
            let meldung = Rect::from_min_size(knoepfe.min - vec2(0.0, 26.0), vec2(mitte.width(), 24.0));
            let zeit_hoehe = (mitte.height() * 0.24).clamp(150.0, 210.0);
            let zeit = Rect::from_min_size(meldung.min - vec2(0.0, zeit_hoehe + 6.0), vec2(mitte.width(), zeit_hoehe));
            let video = Rect::from_min_max(mitte.min, pos2(mitte.right(), zeit.top() - ABSTAND));

            karte(ui, links, KARTE, 16.0, |ui| self.liste(ui));
            self.video(ui, video);
            karte(ui, zeit, KARTE, 14.0, |ui| self.timeline(ui));
            ui.painter().text(meldung.center(), Align2::CENTER_CENTER, &self.meldung.0, normal(15.0), self.meldung.1);
            ui.scope_builder(egui::UiBuilder::new().max_rect(knoepfe), |ui| self.knoepfe(ui));
            karte(ui, rechts, KARTE, 14.0, |ui| self.stimme(ui));
        });

        self.aenderungen(ui, klang_vorher, konfig_vorher);

        // Während der Wiedergabe jedes Bild, sonst nur für die Pegelanzeige
        if self.player.is_some() {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
    }

    /// Speichert geänderte Einstellungen, sobald die Maus losgelassen ist
    fn aenderungen(&mut self, ui: &Ui, klang: dsp::Klang, konfig: crate::projekt::Einstellungen) {
        if klang != self.projekt.zustand.klang {
            self.ungespeichert = true;
            self.klang_neu = true;
        }
        if konfig != self.konfig {
            if konfig.mikrofon != self.konfig.mikrofon {
                self.stopp();
                self.meldung.0.clear();
                self.geraete_neu();
            }
            if let Err(e) = self.konfig.speichern() {
                self.sage(format!("Einstellungen nicht gespeichert: {e}"), ROT);
            }
        }
        if ui.input(|i| i.pointer.any_down()) {
            return;
        }
        if self.ungespeichert {
            self.speichern();
        }
        if std::mem::take(&mut self.klang_neu) {
            self.take_welle_laden();
            // Beim Anhören die Änderung sofort hörbar machen
            if let Some(Modus::Anhoeren(t)) = self.player.as_ref().map(|p| p.modus) {
                self.abspielen(Modus::Anhoeren(t));
            }
        }
    }

    fn tasten(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) {
            return;
        }
        let t = |k| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
        if t(Key::Space) {
            self.leertaste();
        }
        if t(Key::Escape) {
            self.stopp();
        }
        if self.nimmt_auf() {
            return; // nichts anderes darf eine Aufnahme stören
        }
        for (taste, modus) in
            [(Key::F, Modus::Fuehrung), (Key::P, Modus::Proben), (Key::R, Modus::Aufnahme)]
        {
            if t(taste) {
                self.abspielen(modus);
            }
        }
        if t(Key::Enter) {
            self.passt();
        }
        if t(Key::ArrowDown) {
            self.weiter(1);
        }
        if t(Key::ArrowUp) {
            self.weiter(-1);
        }
    }

    fn menue(&mut self, ui: &mut Ui) {
        let frei = !self.nimmt_auf();
        egui::MenuBar::new().ui(ui, |ui| {
            let (platz, _) = ui.allocate_exact_size(vec2(26.0, 20.0), Sense::hover());
            marke(ui, platz.center(), 18.0);
            ui.add_enabled_ui(frei, |ui| {
                ui.menu_button("Projekt", |ui| {
                    if ui.add_enabled(self.export.is_none(), Button::new("Projekt wechseln")).clicked() {
                        self.stopp();
                        self.speichern();
                        self.wechseln = true;
                    }
                    if ui.button("Projektordner öffnen").clicked() {
                        let _ = std::process::Command::new("explorer").arg(&self.projekt.ordner).spawn();
                    }
                    ui.separator();
                    let fertige: Vec<_> = (0..self.projekt.clips.len())
                        .filter_map(|i| Some((i, self.projekt.fertiger_take(&self.projekt.clips[i])?)))
                        .collect();
                    let an = !fertige.is_empty() && self.export.is_none();
                    if ui
                        .add_enabled(an, Button::new("Alle fertigen neu speichern"))
                        .on_hover_text("Wendet den jetzigen Klang auf alle fertigen Clips an.")
                        .clicked()
                    {
                        self.exportieren(fertige);
                    }
                });
                ui.menu_button("Audio", |ui| {
                    ui.menu_button("Mikrofon", |ui| geraetewahl(ui, &self.mikros, &mut self.konfig.mikrofon));
                    ui.menu_button("Kopfhörer", |ui| geraetewahl(ui, &self.ausgaben, &mut self.konfig.ausgabe));
                    if ui.button("Geräte neu suchen").clicked() {
                        self.stopp();
                        self.meldung.0.clear();
                        self.geraete_neu();
                    }
                });
                ui.menu_button("Hilfe", |ui| {
                    for (taste, was) in [
                        ("F", "Führung ansehen"),
                        ("P", "Proben"),
                        ("R", "Aufnehmen"),
                        ("Leertaste", "Take anhören / Stopp"),
                        ("Enter", "Passt!"),
                        ("Pfeil hoch / runter", "Clip wechseln"),
                        ("Esc", "Stopp"),
                    ] {
                        ui.label(format!("{taste}:  {was}"));
                    }
                    ui.separator();
                    ui.label(RichText::new(format!("{NAME} {VERSION} · {HERSTELLER}")).color(GRAU));
                    ui.label(RichText::new("Nutzt FFmpeg (ffmpeg.org) unter der LGPL 2.1").small().color(GRAU));
                });
            });
        });
    }

    fn liste(&mut self, ui: &mut Ui) {
        ui.add_enabled_ui(!self.nimmt_auf(), |ui| {
            ui.add(egui::Label::new(RichText::new(self.projekt.name()).heading()).truncate());
            let mut rollen: Vec<String> = self.projekt.clips.iter().map(|c| c.rolle.clone()).collect();
            rollen.dedup();
            let text = format!("{} Clips · {} Rollen", self.projekt.clips.len(), rollen.len());
            ui.label(RichText::new(text).small().color(GRAU));
            ui.add_space(4.0);
            let vorher = self.rolle.clone();
            ui.scope(|ui| {
                ui.spacing_mut().interact_size.y = 36.0;
                egui::ComboBox::from_id_salt("rolle")
                    .width(ui.available_width())
                    .selected_text(self.rolle.as_ref().map_or("Alle Rollen".into(), |r| format!("Rolle: {r}")))
                    .show_ui(ui, |ui| {
                        ui.spacing_mut().interact_size.y = 26.0;
                        eintrag(ui, &mut self.rolle, None, "Alle Rollen");
                        for r in rollen {
                            eintrag(ui, &mut self.rolle, Some(r.clone()), &r);
                        }
                    });
            });
            let v = self.sichtbar();
            if self.rolle != vorher && !v.contains(&self.clip) {
                let offen = v.iter().find(|&&i| !self.projekt.clips[i].fertig);
                self.waehle(*offen.unwrap_or(&v[0]));
            }
            let fertig = v.iter().filter(|&&i| self.projekt.clips[i].fertig).count();
            ui.add_space(6.0);
            ui.label(RichText::new(format!("{fertig} von {} fertig", v.len())).small().color(GRAU));
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
            ui.painter().rect_filled(r, 4.0, RAND);
            let voll = vec2(r.width() * fertig as f32 / v.len() as f32, 8.0);
            ui.painter().rect_filled(Rect::from_min_size(r.min, voll), 4.0, AMBER);
            ui.add_space(6.0);

            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut klick = None;
                for i in v {
                    let c = &self.projekt.clips[i];
                    let nr = c.name.strip_suffix(&format!("_{}", c.rolle)).unwrap_or(&c.name);
                    let aktiv = i == self.clip;
                    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                    let status = c.status();
                    let wort = match status {
                        Status::Fertig => "fertig",
                        Status::Aufgenommen => "Take da",
                        Status::Offen => "offen",
                    };
                    r.widget_info(|| {
                        let text = format!("{nr} {} {wort}", c.rolle);
                        egui::WidgetInfo::selected(egui::Role::Button, true, aktiv, text)
                    });
                    if aktiv && std::mem::take(&mut self.scrollen) {
                        r.scroll_to_me(Some(Align::Center));
                    }
                    let p = ui.painter();
                    if aktiv {
                        p.rect_filled(rect, 4.0, AMBER.gamma_multiply(0.13));
                        p.rect_filled(Rect::from_min_size(rect.min, vec2(3.0, rect.height())), 1.0, AMBER);
                    } else if r.hovered() {
                        p.rect_filled(rect, 4.0, Color32::from_white_alpha(8));
                    }
                    p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, KARTE2));
                    let punkt = rect.left_center() + vec2(18.0, 0.0);
                    match status {
                        Status::Fertig => p.circle_filled(punkt, 5.5, GRUEN),
                        Status::Aufgenommen => p.circle_filled(punkt, 5.5, AMBER),
                        Status::Offen => p.circle_stroke(punkt, 5.0, Stroke::new(1.3, GRAU)),
                    };
                    p.text(rect.left_center() + vec2(36.0, 0.0), Align2::LEFT_CENTER, nr, fett(16.0), TEXT);
                    p.text(rect.left_center() + vec2(94.0, 0.0), Align2::LEFT_CENTER, &c.rolle, normal(15.0), TEXT);
                    p.text(rect.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, wort, normal(13.0), GRAU);
                    if r.clicked() {
                        klick = Some(i);
                    }
                }
                if let Some(i) = klick {
                    self.waehle(i);
                    self.scrollen = false;
                }
            });
        });
    }

    fn video(&self, ui: &Ui, rect: Rect) {
        let p = ui.painter();
        p.rect_filled(rect, 14.0, Color32::BLACK);
        let g = (rect.width() / 16.0).min(rect.height() / 9.0);
        let bild = Rect::from_center_size(rect.center(), vec2(16.0 * g, 9.0 * g));
        match &self.textur {
            Some(t) => {
                let ecken = if bild.width() > rect.width() - 14.0 { 14 } else { 0 };
                egui::Image::from_texture((t.id(), bild.size())).corner_radius(ecken).paint_at(ui, bild);
            }
            None => {
                let name = &self.projekt.clips[self.clip].name;
                p.text(rect.center(), Align2::CENTER_CENTER, name.replace('_', " · "), fett(42.0), GRAU);
                p.text(rect.center() + vec2(0.0, 44.0), Align2::CENTER_CENTER, "Führung startet das Video", normal(16.0), GRAU);
            }
        }
        let rand = if self.nimmt_auf() { Stroke::new(4.0, ROT) } else { Stroke::new(1.0, RAND) };
        p.rect_stroke(rect, 14.0, rand, StrokeKind::Inside);
    }

    fn timeline(&mut self, ui: &mut Ui) {
        let name = self.projekt.clips[self.clip].name.replace('_', " · ");
        let position = self.player.as_ref().and_then(|p| p.position());
        let dauer = self.dauer();
        ui.horizontal(|ui| {
            ui.set_height(26.0);
            ui.label(RichText::new(name).font(fett(16.0)));
            if dauer > 0.0 {
                let text = format!("{:.1} / {dauer:.1} s", position.unwrap_or(0.0).min(dauer));
                ui.label(RichText::new(text).color(GRAU));
            }
            ui.add_enabled_ui(!self.nimmt_auf(), |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.takes(ui));
            });
        });

        let r = ui.available_rect_before_wrap();
        let spur = Rect::from_min_max(pos2(r.left() + 74.0, r.top()), r.max);
        let p = ui.painter();
        let lineal = 20.0;
        let hoehe = (r.height() - lineal) / 2.4;
        let oben = Rect::from_min_size(pos2(spur.left(), r.top() + lineal), vec2(spur.width(), hoehe));
        let unten = Rect::from_min_max(oben.left_bottom(), spur.max);
        let x = |s: f64| spur.left() + (s / dauer.max(0.1)) as f32 * spur.width();
        if dauer > 0.0 {
            let weite = if dauer > 20.0 { 5 } else if dauer > 10.0 { 2 } else { 1 };
            for s in (0..=dauer as usize).step_by(weite) {
                let px = x(s as f64);
                p.vline(px, r.top()..=spur.bottom(), Stroke::new(1.0, KARTE2));
                if px < spur.right() - 24.0 {
                    p.text(pos2(px + 5.0, r.top() + 8.0), Align2::LEFT_CENTER, format!("{s} s"), normal(12.0), GRAU);
                }
            }
        }
        p.rect_filled(Rect::from_min_max(pos2(r.left(), unten.top()), unten.max), 6.0, KARTE2);
        let live = self.nimmt_auf();
        let take_name = if live { "Live".to_string() } else { self.take.map_or("Take".into(), |t| format!("Take {t}")) };
        p.text(pos2(r.left() + 6.0, oben.center().y), Align2::LEFT_CENTER, "Führung", normal(14.0), GRAU);
        let farbe = if live { ROT } else { TEXT };
        p.text(pos2(r.left() + 6.0, unten.center().y), Align2::LEFT_CENTER, take_name, normal(14.0), farbe);

        let gesamt = (dauer * crate::WELLE_RATE as f64) as usize;
        welle(ui, oben.shrink2(vec2(0.0, 3.0)), &self.welle_fuehrung, gesamt, Color32::from_rgb(120, 122, 126));
        if live {
            welle(ui, unten.shrink2(vec2(0.0, 5.0)), &self.welle_live, gesamt, ROT);
        } else {
            if self.take.is_some() {
                welle(ui, unten.shrink2(vec2(0.0, 5.0)), &self.welle_take, gesamt, Color32::from_rgb(205, 206, 204));
            } else {
                p.text(unten.center(), Align2::CENTER_CENTER, "Noch keine Aufnahme", normal(14.0), GRAU);
            }
        }
        if let Some(s) = position.filter(|s| *s <= dauer) {
            let px = x(s);
            p.vline(px, r.top() + 6.0..=spur.bottom(), Stroke::new(2.0, AMBER));
            let d = vec![pos2(px - 6.0, r.top()), pos2(px + 6.0, r.top()), pos2(px, r.top() + 9.0)];
            p.add(egui::Shape::convex_polygon(d, AMBER, Stroke::NONE));
        }
    }

    /// Auswahl der Takes, rechtsbündig (neuester rechts)
    fn takes(&mut self, ui: &mut Ui) {
        let c = &self.projekt.clips[self.clip];
        let fertig = self.projekt.fertiger_take(c);
        for t in c.takes.clone().into_iter().rev().take(6) {
            let text = if fertig == Some(t) { format!("Take {t} (fertig)") } else { format!("Take {t}") };
            let aktiv = self.take == Some(t);
            let farbe = if aktiv { AMBER } else { GRAU };
            let k = Button::new(RichText::new(text).small().color(farbe)).stroke(Stroke::new(1.0, if aktiv { AMBER } else { RAND }));
            if ui.add(k).clicked() {
                self.take_waehlen(Some(t));
                self.abspielen(Modus::Anhoeren(t));
            }
        }
    }

    fn knoepfe(&mut self, ui: &mut Ui) {
        let modus = self.player.as_ref().map(|p| p.modus);
        let auf = self.nimmt_auf();
        let mut aktion = None;
        let mut stopp = false;
        let mut passt = false;
        // Der rote Knopf bleibt in der Mitte, auch wenn sich Beschriftungen ändern
        let r = ui.max_rect();
        let (m, luecke) = (r.center(), 44.0);
        let links = Rect::from_min_max(r.min, pos2(m.x - luecke, r.max.y));
        let rechts = Rect::from_min_max(pos2(m.x + luecke, r.min.y), r.max);
        let mut taste = |ui: &mut Ui, s: Symbol, text: &str, kuerzel: &str, m: Modus, an: bool| {
            let laeuft = modus == Some(m);
            let (s, text) = if laeuft { (Symbol::Stopp, "Stopp") } else { (s, text) };
            if knopf(ui, s, text, KARTE2, laeuft || (an && !auf)).on_hover_text(format!("Taste {kuerzel}")).clicked() {
                if laeuft { stopp = true } else { aktion = Some(m) }
            }
        };
        let hat_fuehrung = self.projekt.clips[self.clip].fuehrung.is_some();
        ui.scope_builder(egui::UiBuilder::new().max_rect(links).layout(Layout::right_to_left(Align::Center)), |ui| {
            taste(ui, Symbol::Mikrofon, "Proben", "P", Modus::Proben, true);
            taste(ui, Symbol::Kopfhoerer, "Führung", "F", Modus::Fuehrung, hat_fuehrung);
        });
        let t = self.take;
        ui.scope_builder(egui::UiBuilder::new().max_rect(rechts).layout(Layout::left_to_right(Align::Center)), |ui| {
            taste(ui, Symbol::Start, "Anhören", "Leertaste", Modus::Anhoeren(t.unwrap_or(0)), t.is_some());
            let an = t.is_some() && !auf && self.export.is_none();
            passt = knopf(ui, Symbol::Haken, "Passt!", GRUEN, an)
                .on_hover_text("Speichert den Take fertig bearbeitet (Enter)")
                .clicked();
        });
        let rund = Rect::from_center_size(m, vec2(64.0, 64.0));
        let k = ui
            .scope_builder(egui::UiBuilder::new().max_rect(rund), |ui| aufnahmeknopf(ui, auf, auf || self.mikrofon.is_some()))
            .inner
            .on_hover_text(if auf { "Abbrechen (Leertaste)" } else { "Aufnehmen (R)" });
        if k.clicked() {
            if auf { stopp = true } else { aktion = Some(Modus::Aufnahme) }
        }
        if stopp {
            self.stopp();
        }
        if let Some(m) = aktion {
            self.abspielen(m);
        }
        if passt {
            self.passt();
        }
    }

    fn stimme(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Stimme").heading());
        let (text, farbe) = match &self.mikrofon {
            None => ("Kein Mikrofon. Auswahl im Menü Audio.".to_string(), ROT),
            Some(_) if self.uebersteuert > 0.0 => ("Zu laut! Mikrofon leiser drehen.".into(), ROT),
            Some(m) => (format!("Eingang: {}", m.name), GRAU),
        };
        ui.add(egui::Label::new(RichText::new(text).small().color(farbe)).truncate());
        ui.add_space(8.0);
        let hoehe = (ui.available_height() - 360.0).clamp(130.0, 300.0);
        self.pegelanzeige(ui, hoehe);
        ui.add_space(8.0);

        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let messbar = self.take.is_some() && !self.nimmt_auf();
            let mut auto = false;
            let k = &mut self.projekt.zustand.klang;
            effekt(ui, "Rauschen entfernen", format!("Stärke: {:.0} %", k.rauschen), &mut k.rauschen_an, |ui, an| {
                regler(ui, an, &mut k.rauschen, 0.0..=100.0);
            });
            effekt(ui, "Noise Gate", format!("Schwelle: {:.0} dB", k.gate_db), &mut k.gate_an, |ui, an| {
                regler(ui, an, &mut k.gate_db, PEGEL_UNTEN..=-10.0);
                auto = ui
                    .add_enabled(messbar, Button::new(RichText::new("Automatisch einstellen").small()))
                    .on_hover_text("Misst das Rauschen im gewählten Take")
                    .on_disabled_hover_text("Dafür brauchst du erst einen Take")
                    .clicked();
            });
            effekt(ui, "Compressor", format!("Stärke: {:.0} %", k.comp), &mut k.comp_an, |ui, an| {
                regler(ui, an, &mut k.comp, 0.0..=100.0);
            });
            effekt(ui, "Alle Clips gleich laut", format!("Zusätzlich: {:+.0} dB", k.gain_db), &mut k.angleichen, |ui, _| {
                regler(ui, true, &mut k.gain_db, -12.0..=24.0);
            });
            ui.add_space(2.0);
            ui.label(RichText::new(format!("Feinabgleich: {:+.0} ms", k.versatz_ms)).small().color(GRAU))
                .on_hover_text("Falls deine Stimme immer etwas zu früh oder zu spät kommt.\nMinus = früher, Plus = später.");
            regler(ui, true, &mut k.versatz_ms, -200.0..=200.0);
            let laut = &mut self.projekt.zustand.film_lautstaerke;
            ui.label(RichText::new(format!("Film im Kopfhörer: {:.0} %", *laut * 100.0)).small().color(GRAU));
            let vorher = *laut;
            regler(ui, true, laut, 0.0..=1.5);
            self.ungespeichert |= vorher != *laut;
            self.regler.film.set(*laut);
            ui.horizontal(|ui| {
                let mut original = self.regler.original.load(Relaxed);
                if schalter(ui, &mut original, "Ohne Bearbeitung anhören").changed() {
                    self.regler.original.store(original, Relaxed);
                }
                ui.label(RichText::new("Ohne Bearbeitung anhören").small());
            });
            if ui.button(RichText::new("Standardwerte").small()).clicked() {
                self.projekt.zustand.klang = Default::default();
            }
            if auto {
                self.gate_messen();
            }
        });
    }

    /// Zwei Segmentbalken mit Skala, Spitzenwert und verschiebbarer Gate-Linie
    fn pegelanzeige(&mut self, ui: &mut Ui, hoehe: f32) {
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), hoehe), Sense::click_and_drag());
        let innen = rect.shrink2(vec2(0.0, 8.0));
        let y = |db: f32| innen.bottom() - innen.height() * ((db - PEGEL_UNTEN) / -PEGEL_UNTEN).clamp(0.0, 1.0);
        let k = &mut self.projekt.zustand.klang;
        if k.gate_an && let Some(z) = r.interact_pointer_pos() {
            let db = PEGEL_UNTEN + (innen.bottom() - z.y) / innen.height() * -PEGEL_UNTEN;
            k.gate_db = db.round().clamp(PEGEL_UNTEN, -10.0);
        }
        let p = ui.painter();
        let (breite, luecke) = (20.0, 5.0);
        let x0 = rect.center().x - breite - luecke / 2.0 - 14.0;
        for db in (0..=60).step_by(10) {
            let py = y(-(db as f32));
            p.text(pos2(x0 - 16.0, py), Align2::RIGHT_CENTER, format!("-{db}").replace("-0", "0"), normal(12.0), GRAU);
            p.hline(x0 - 11.0..=x0 - 5.0, py, Stroke::new(1.0, GRAU));
        }
        const SEGMENTE: usize = 60; // eines pro dB
        let h = innen.height() / SEGMENTE as f32;
        for kanal in 0..2 {
            let x = x0 + kanal as f32 * (breite + luecke);
            let pegel = dsp::db(self.pegel[kanal]);
            let spitze = dsp::db(self.spitze[kanal]);
            for i in 0..SEGMENTE {
                let db = PEGEL_UNTEN + i as f32;
                let voll = if db >= -6.0 {
                    ROT
                } else if db >= -24.0 {
                    AMBER
                } else {
                    Color32::from_rgb(176, 178, 176)
                };
                let halten = spitze > PEGEL_UNTEN && (db..db + 1.0).contains(&spitze.min(-0.01));
                let farbe = if db < pegel || halten { voll } else { KARTE2 };
                let oben = innen.bottom() - (i + 1) as f32 * h;
                p.rect_filled(Rect::from_min_size(pos2(x, oben), vec2(breite, (h - 1.2).max(1.0))), 0.5, farbe);
            }
        }
        let ende = x0 + 2.0 * breite + luecke;
        if k.gate_an {
            let py = y(k.gate_db);
            p.hline(x0 - 6.0..=ende + 8.0, py, Stroke::new(2.0, TEXT));
            p.text(pos2(ende + 14.0, py), Align2::LEFT_CENTER, format!("Gate {:.0} dB", k.gate_db), normal(13.0), TEXT);
        }
        let hoechst = dsp::db(self.spitze[0].max(self.spitze[1]));
        // Nicht über die Gate-Beschriftung schreiben
        if hoechst > PEGEL_UNTEN && (!k.gate_an || (y(hoechst) - y(k.gate_db)).abs() > 16.0) {
            let farbe = if hoechst >= -6.0 { ROT } else { GRAU };
            p.text(pos2(ende + 14.0, y(hoechst)), Align2::LEFT_CENTER, format!("{hoechst:.0} dB"), normal(13.0), farbe);
        }
        r.on_hover_text("Ziel beim Sprechen: Spitzen im gelben Bereich.\nDie weiße Linie ist das Gate, du kannst sie ziehen.");
    }
}

fn effekt(ui: &mut Ui, name: &str, wert: String, an: &mut bool, inhalt: impl FnOnce(&mut Ui, bool)) {
    egui::Frame::new()
        .fill(KARTE2)
        .stroke(Stroke::new(1.0, RAND))
        .corner_radius(9.0)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new(name).font(fett(15.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| schalter(ui, an, name));
            });
            ui.label(RichText::new(wert).small().color(GRAU));
            inhalt(ui, *an);
        });
}

fn regler(ui: &mut Ui, an: bool, wert: &mut f32, bereich: std::ops::RangeInclusive<f32>) {
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = ui.available_width();
        ui.spacing_mut().slider_rail_height = 4.0;
        ui.spacing_mut().interact_size.y = 16.0;
        let v = ui.visuals_mut();
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
            w.fg_stroke = Stroke::NONE;
            w.corner_radius = egui::CornerRadius::same(2); // sonst ragt der Balken über den Griff
        }
        let bahn = v.widgets.inactive.bg_fill;
        let alt = *wert;
        let mut neu = alt;
        let r = ui.add_enabled(an, Slider::new(&mut neu, bereich.clone()).show_value(false));
        if r.changed() {
            *wert = if *bereich.end() > 2.0 { neu.round() } else { neu };
        }
        // Griff in Akzentfarbe über den Standardgriff zeichnen
        let t = (*wert - bereich.start()) / (bereich.end() - bereich.start());
        let rad = r.rect.height() / 2.5;
        let x = egui::lerp(r.rect.left() + rad..=r.rect.right() - rad, t.clamp(0.0, 1.0));
        let farbe = if an { AMBER } else { bahn };
        ui.painter().circle_filled(pos2(x, r.rect.center().y), if r.hovered() { 8.0 } else { 7.0 }, farbe);
    });
}

/// Auswahlzeile mit dunkler Schrift auf Akzentfarbe
fn eintrag(ui: &mut Ui, wahl: &mut Option<String>, wert: Option<String>, text: &str) {
    let aktiv = *wahl == wert;
    let farbe = if aktiv { Color32::BLACK } else { TEXT };
    if ui.selectable_label(aktiv, RichText::new(text).color(farbe)).clicked() {
        *wahl = wert;
        ui.close();
    }
}

fn geraetewahl(ui: &mut Ui, liste: &[Geraet], wahl: &mut Option<String>) {
    eintrag(ui, wahl, None, "Windows-Standard");
    for g in liste {
        eintrag(ui, wahl, Some(g.id.clone()), &g.name);
    }
    if wahl.as_ref().is_some_and(|w| !liste.iter().any(|g| g.id == *w)) {
        ui.label(RichText::new("Das gewählte Gerät ist nicht angeschlossen.").color(ROT));
    }
}

/// Spitzenwerte für die Anzeige, `WELLE_RATE` Werte pro Sekunde
pub fn spitzen(x: impl ExactSizeIterator<Item = f32>) -> Vec<f32> {
    let block = dsp::RATE as usize / crate::WELLE_RATE;
    let mut v = vec![0f32; x.len().div_ceil(block)];
    for (i, s) in x.enumerate() {
        v[i / block] = v[i / block].max(s.abs());
    }
    v
}

