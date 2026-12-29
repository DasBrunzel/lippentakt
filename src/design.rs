//! Farben, Schriften und Bausteine der Oberfläche.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect, Response, Sense,
    Shape, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, Role, pos2, vec2,
};
use std::sync::Arc;

pub const GRUND: Color32 = Color32::from_rgb(24, 25, 27);
pub const LEISTE: Color32 = Color32::from_rgb(30, 31, 33);
pub const KARTE: Color32 = Color32::from_rgb(34, 36, 39);
pub const KARTE2: Color32 = Color32::from_rgb(43, 45, 49);
pub const RAND: Color32 = Color32::from_rgb(58, 60, 65);
pub const TEXT: Color32 = Color32::from_rgb(238, 238, 236);
pub const GRAU: Color32 = Color32::from_rgb(158, 160, 164);
pub const AMBER: Color32 = Color32::from_rgb(245, 160, 35);
pub const ROT: Color32 = Color32::from_rgb(226, 62, 56);
pub const GRUEN: Color32 = Color32::from_rgb(46, 160, 88);
const RADIUS: u8 = 14;

pub fn normal(groesse: f32) -> FontId {
    FontId::proportional(groesse)
}
pub fn fett(groesse: f32) -> FontId {
    FontId::new(groesse, FontFamily::Name("fett".into()))
}

pub fn einrichten(ctx: &egui::Context) {
    // Windows-Schrift benutzen; fehlt sie, bleibt die eingebaute.
    let mut f = FontDefinitions::default();
    let ordner = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts");
    let mut fette = f.families[&FontFamily::Proportional].clone();
    for (datei, name) in [("segoeui.ttf", "segoe"), ("seguisb.ttf", "segoe-fett")] {
        if let Ok(b) = std::fs::read(ordner.join(datei)) {
            f.font_data.insert(name.into(), Arc::new(FontData::from_owned(b)));
            if name == "segoe" {
                f.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, name.into());
            } else {
                fette.insert(0, name.into());
            }
        }
    }
    f.families.insert(FontFamily::Name("fett".into()), fette);
    ctx.set_fonts(f);

    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        use egui::TextStyle::*;
        s.text_styles.insert(Body, normal(15.0));
        s.text_styles.insert(Button, normal(15.0));
        s.text_styles.insert(Small, normal(13.0));
        s.text_styles.insert(Heading, fett(21.0));
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        v.panel_fill = GRUND;
        v.window_fill = KARTE2;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = AMBER;
        v.selection.stroke = Stroke::new(1.0, Color32::BLACK);
        v.slider_trailing_fill = true;
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(8);
            w.bg_stroke = Stroke::new(1.0, RAND);
            w.expansion = 0.0;
        }
        v.widgets.inactive.weak_bg_fill = KARTE2;
        v.widgets.inactive.bg_fill = Color32::from_rgb(70, 72, 77);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(56, 58, 63);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(66, 68, 74);
        v.widgets.open.weak_bg_fill = Color32::from_rgb(56, 58, 63);
    });
}

/// Abgerundete Fläche mit Inhalt an fester Stelle
pub fn karte<R>(ui: &mut Ui, rect: Rect, farbe: Color32, innen: f32, inhalt: impl FnOnce(&mut Ui) -> R) -> R {
    ui.painter().rect(rect, RADIUS, farbe, Stroke::new(1.0, RAND), StrokeKind::Inside);
    ui.scope_builder(UiBuilder::new().max_rect(rect.shrink(innen)), inhalt).inner
}

pub fn schalter(ui: &mut Ui, an: &mut bool, name: &str) -> Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    if r.clicked() {
        *an = !*an;
        r.mark_changed();
    }
    r.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *an, name));
    let t = ui.ctx().animate_bool_responsive(r.id, *an);
    let bahn = Color32::from_rgb(82, 84, 89).lerp_to_gamma(AMBER, t);
    ui.painter().rect_filled(rect, 10.0, bahn);
    let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, t);
    let knopf = Color32::from_rgb(200, 200, 200).lerp_to_gamma(Color32::from_rgb(40, 32, 20), t);
    ui.painter().circle_filled(pos2(x, rect.center().y), 7.0, knopf);
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Symbol {
    Kopfhoerer,
    Mikrofon,
    Start,
    Stopp,
    Haken,
}

fn symbol(ui: &Ui, s: Symbol, m: Pos2, f: Color32) {
    let p = ui.painter();
    let l = Stroke::new(1.6, f);
    let bogen = |mitte: Pos2, r: f32, von: f32, bis: f32| {
        let punkte = (0..=16)
            .map(|i| {
                let a = egui::lerp(von..=bis, i as f32 / 16.0).to_radians();
                mitte + vec2(a.cos(), a.sin()) * r
            })
            .collect();
        p.add(Shape::line(punkte, l));
    };
    match s {
        Symbol::Kopfhoerer => {
            bogen(m + vec2(0.0, 1.0), 7.0, 180.0, 360.0);
            for x in [-6.0, 6.0] {
                p.rect_stroke(Rect::from_center_size(m + vec2(x, 4.0), vec2(4.0, 7.0)), 1.5, l, StrokeKind::Middle);
            }
        }
        Symbol::Mikrofon => {
            p.rect_stroke(Rect::from_center_size(m - vec2(0.0, 3.0), vec2(5.5, 10.0)), 2.7, l, StrokeKind::Middle);
            bogen(m - vec2(0.0, 1.0), 6.0, 0.0, 180.0);
            p.line_segment([m + vec2(0.0, 5.0), m + vec2(0.0, 8.0)], l);
        }
        Symbol::Start => {
            let d = vec![m + vec2(-4.5, -6.5), m + vec2(6.5, 0.0), m + vec2(-4.5, 6.5)];
            p.add(Shape::closed_line(d, l));
        }
        Symbol::Stopp => {
            p.rect_filled(Rect::from_center_size(m, vec2(11.0, 11.0)), 2.0, f);
        }
        Symbol::Haken => {
            let d = vec![m + vec2(-6.0, 0.5), m + vec2(-1.8, 4.8), m + vec2(6.5, -4.8)];
            p.add(Shape::line(d, Stroke::new(2.2, f)));
        }
    }
}

pub const KNOPF_HOEHE: f32 = 42.0;

pub fn knopf(ui: &mut Ui, s: Symbol, text: &str, grund: Color32, an: bool) -> Response {
    let g = ui.painter().layout_no_wrap(text.to_owned(), normal(16.0), TEXT);
    let groesse = vec2(g.size().x + 54.0, KNOPF_HOEHE);
    let r = ui.add_enabled_ui(an, |ui| ui.allocate_exact_size(groesse, Sense::click()).1).inner;
    r.widget_info(|| WidgetInfo::labeled(Role::Button, an, text));
    let hell = if r.is_pointer_button_down_on() { 0.18 } else if r.hovered() && an { 0.09 } else { 0.0 };
    let deckung = if an { 1.0 } else { 0.4 };
    let grund = grund.lerp_to_gamma(Color32::WHITE, hell).gamma_multiply(deckung);
    let farbe = TEXT.gamma_multiply(deckung);
    let rand = if grund == KARTE2.gamma_multiply(deckung) { RAND } else { Color32::TRANSPARENT };
    ui.painter().rect(r.rect, 9.0, grund, Stroke::new(1.0, rand), StrokeKind::Inside);
    symbol(ui, s, r.rect.left_center() + vec2(22.0, 0.0), farbe);
    ui.painter().galley(r.rect.left_center() + vec2(38.0, -g.size().y / 2.0), g, farbe);
    r
}

/// Runder Aufnahmeknopf. Während der Aufnahme pulsiert er und zeigt ein Stopp-Quadrat.
pub fn aufnahmeknopf(ui: &mut Ui, laeuft: bool, an: bool) -> Response {
    let r = ui.add_enabled_ui(an, |ui| ui.allocate_exact_size(vec2(64.0, 64.0), Sense::click()).1).inner;
    r.widget_info(|| WidgetInfo::labeled(Role::Button, an, if laeuft { "Aufnahme abbrechen" } else { "Aufnehmen" }));
    let m = r.rect.center();
    let f = if an { ROT } else { ROT.gamma_multiply(0.35) };
    if laeuft {
        let puls = (ui.input(|i| i.time) * 4.0).sin() as f32 * 0.5 + 0.5;
        ui.painter().circle_filled(m, 28.0 + 4.0 * puls, ROT.gamma_multiply(0.3));
    }
    let f = if r.hovered() && an { f.lerp_to_gamma(Color32::WHITE, 0.12) } else { f };
    ui.painter().circle_filled(m, 27.0, f);
    let innen = Color32::from_rgb(255, 205, 200).gamma_multiply(if an { 1.0 } else { 0.4 });
    if laeuft {
        ui.painter().rect_filled(Rect::from_center_size(m, vec2(18.0, 18.0)), 3.0, innen);
    } else {
        ui.painter().circle_filled(m, 10.0, innen);
    }
    r
}

/// Balken einer Wellenform als Markenzeichen, auch für das Fenstersymbol
const MARKE: [f32; 5] = [0.35, 0.75, 1.0, 0.6, 0.3];

pub fn marke(ui: &Ui, mitte: Pos2, hoehe: f32) {
    let b = hoehe / 7.0;
    for (i, h) in MARKE.iter().enumerate() {
        let m = mitte + vec2((i as f32 - 2.0) * b * 1.8, 0.0);
        ui.painter().rect_filled(Rect::from_center_size(m, vec2(b, hoehe * h)), b / 2.0, AMBER);
    }
}

pub fn fenstersymbol() -> egui::IconData {
    const N: usize = 64;
    let mut rgba = vec![0u8; N * N * 4];
    for (i, h) in MARKE.iter().enumerate() {
        let x0 = 4 + i * 12;
        let halb = (h * 28.0) as usize;
        for y in N / 2 - halb..N / 2 + halb {
            for x in x0..x0 + 8 {
                rgba[(y * N + x) * 4..][..4].copy_from_slice(&AMBER.to_array());
            }
        }
    }
    egui::IconData { rgba, width: N as u32, height: N as u32 }
}

/// Zeichnet Spitzenwerte (0..1) gespiegelt um die Mitte. `bis` = Anteil der Breite, der gefüllt ist.
pub fn welle(ui: &Ui, rect: Rect, spitzen: &[f32], gesamt: usize, farbe: Color32) {
    let p = ui.painter();
    p.hline(rect.x_range(), rect.center().y, Stroke::new(1.0, farbe.gamma_multiply(0.4)));
    if spitzen.is_empty() || gesamt == 0 {
        return;
    }
    let schritt = 3.0;
    let n = (rect.width() / schritt) as usize;
    for i in 0..n {
        let (a, b) = (i * gesamt / n, ((i + 1) * gesamt / n).max(i * gesamt / n + 1));
        let Some(teil) = spitzen.get(a..b.min(spitzen.len())) else { break };
        let v = teil.iter().fold(0f32, |m, s| m.max(*s)).min(1.0);
        // Leise Stellen etwas anheben, damit man sie sieht
        let h = v.powf(0.7) * rect.height() / 2.0;
        if h > 0.6 {
            let x = rect.left() + (i as f32 + 0.5) * schritt;
            p.vline(x, rect.center().y - h..=rect.center().y + h, Stroke::new(1.8, farbe));
        }
    }
}
