//! The editor: a rack of modules joined by virtual cables, a patch matrix over
//! the same patch, the preset voices, controller maps and help.

use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use nih_plug::prelude::*;
use nih_plug_egui::egui::{
    self, epaint::CubicBezierShape, Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, RichText, Sense, Shape, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2,
};
use nih_plug_egui::{create_egui_editor, EguiState};

use synth_core::maps::MapFile;
use synth_core::module::{Category, Knob, ModuleDesc, Signal};
use synth_core::modules;
use synth_core::patch::{Mapping, ModuleInst, Patch, Target};
use synth_core::presets::{self, Controller};

use crate::{ClockMode, Shared, SynthParams};

pub const WIDTH: u32 = 1360;
pub const HEIGHT: u32 = 860;

const UNIT: f32 = 58.0;
const HEADER: f32 = 26.0;
const KNOB_W: f32 = 56.0;
const KNOB_H: f32 = 58.0;
const JACK_W: f32 = 52.0;
const JACK_H: f32 = 40.0;
const ROW_GAP: f32 = 14.0;

const BG: Color32 = Color32::from_rgb(18, 20, 26);
const PANEL: Color32 = Color32::from_rgb(34, 38, 48);
const PANEL_HI: Color32 = Color32::from_rgb(44, 49, 62);
const INK: Color32 = Color32::from_rgb(222, 226, 235);
const DIM: Color32 = Color32::from_rgb(140, 148, 165);
const ACCENT: Color32 = Color32::from_rgb(120, 200, 160);

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Rack,
    Matrix,
    Presets,
    Controllers,
    Help,
}

#[derive(Clone)]
enum Learn {
    Knob(u32, String),
    Macro(usize),
}

struct Drag {
    module: u32,
    port: usize,
    output: bool,
}

struct UiState {
    shared: Arc<Shared>,
    params: Arc<SynthParams>,
    tab: Tab,
    drag: Option<Drag>,
    moving: Option<(u32, Vec2)>,
    learn: Option<Learn>,
    search: String,
    save_name: String,
    status: String,
    renaming: Option<(u32, String)>,
    support_tex: Option<egui::TextureHandle>,
    keys_down: Vec<u8>,
    mouse_note: Option<u8>,
    octave: i32,
    cable_alpha: f32,
    gen: u32,
    confirm_delete: Option<String>,
    add_mod: (usize, usize, usize, f32),
    last_cc: Option<(u8, u8)>,
    tutor: crate::tutor::Tutor,
}

/// For Help › Ask the Tutor (standalone only): the manual and a map of the window.
const TUTOR_MANUAL: &str = include_str!("../README.md");
const TUTOR_MAP: &str = "- Top bar: voice count (Mono/Legato), clock and preset name\n- Tabs: Rack (modules and cables), Patch matrix, Presets, Controllers, Help\n- Module browser for adding modules to the rack";

pub fn create(shared: Arc<Shared>, params: Arc<SynthParams>) -> Option<Box<dyn Editor>> {
    let state = UiState {
        gen: shared.generation.load(Ordering::Relaxed),
        shared,
        params: params.clone(),
        tab: Tab::Rack,
        drag: None,
        moving: None,
        learn: None,
        search: String::new(),
        save_name: String::new(),
        status: String::new(),
        renaming: None,
        support_tex: None,
        tutor: Default::default(),
        keys_down: vec![],
        mouse_note: None,
        octave: 4,
        cable_alpha: 0.7,
        confirm_delete: None,
        add_mod: (0, 0, 0, 0.5),
        last_cc: None,
    };
    let es: Arc<EguiState> = params.editor_state.clone();
    create_egui_editor(
        es,
        state,
        |ctx, _| {
            let mut v = egui::Visuals::dark();
            v.panel_fill = BG;
            v.window_fill = PANEL;
            v.extreme_bg_color = Color32::from_rgb(12, 13, 17);
            v.selection.bg_fill = Color32::from_rgb(60, 120, 95);
            ctx.set_visuals(v);
        },
        |ctx, setter, st| {
            crate::tutor::window(ctx, &mut st.tutor, "Ouroboros Synth", TUTOR_MAP, TUTOR_MANUAL, ACCENT);
            draw(ctx, setter, st);
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        },
    )
}

// ------------------------------------------------------------------ helpers

fn signal_color(s: Signal) -> Color32 {
    match s {
        Signal::Audio => Color32::from_rgb(235, 190, 90),
        Signal::Pitch => Color32::from_rgb(110, 170, 255),
        Signal::Gate => Color32::from_rgb(240, 110, 110),
        Signal::Cv => Color32::from_rgb(150, 220, 140),
    }
}

fn category_color(c: Category) -> Color32 {
    match c {
        Category::InOut => Color32::from_rgb(95, 105, 125),
        Category::Sources => Color32::from_rgb(200, 140, 60),
        Category::Voices => Color32::from_rgb(190, 90, 140),
        Category::Filters => Color32::from_rgb(70, 140, 200),
        Category::Modulation => Color32::from_rgb(90, 170, 110),
        Category::Sequencing => Color32::from_rgb(150, 110, 210),
        Category::Logic => Color32::from_rgb(200, 90, 90),
        Category::Effects => Color32::from_rgb(70, 170, 170),
        Category::Utilities => Color32::from_rgb(130, 130, 140),
    }
}

fn cable_color(id: u32, port: usize, alpha: f32) -> Color32 {
    let h = ((id * 97 + port as u32 * 31) % 360) as f32 / 360.0;
    let c = egui::ecolor::Hsva::new(h, 0.65, 0.95, alpha);
    c.into()
}

fn module_label(m: &ModuleInst, d: &ModuleDesc) -> String {
    if m.label.is_empty() {
        d.name.to_string()
    } else {
        m.label.clone()
    }
}

const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];

fn note_name(n: i32) -> String {
    format!("{}{}", NOTE_NAMES[n.rem_euclid(12) as usize], n.div_euclid(12) - 1)
}

/// Where each part of a module goes, relative to its top-left corner.
struct Layout {
    size: Vec2,
    knobs: Vec<Rect>,
    body: Option<Rect>,
    inputs: Vec<Pos2>,
    outputs: Vec<Pos2>,
    io_top: f32,
}

fn body_height(kind: &str) -> f32 {
    match kind {
        "stepseq" => 92.0,
        "scope" => 96.0,
        "tuner" => 44.0,
        "output" => 16.0,
        "granular" | "sampler" | "beatpad" => 20.0,
        _ => 0.0,
    }
}

fn layout(d: &ModuleDesc) -> Layout {
    let w = d.width as f32 * UNIT - 6.0;
    let mut y = HEADER + 4.0;
    let cols = ((w - 6.0) / KNOB_W).floor().max(1.0) as usize;
    let mut knobs = vec![];
    for (i, _) in d.knobs.iter().enumerate() {
        let (r, c) = (i / cols, i % cols);
        let x0 = 3.0 + (w - 6.0 - cols as f32 * KNOB_W) / 2.0;
        knobs.push(Rect::from_min_size(Pos2::new(x0 + c as f32 * KNOB_W, y + r as f32 * KNOB_H), Vec2::new(KNOB_W, KNOB_H)));
    }
    y += (d.knobs.len().div_ceil(cols)) as f32 * KNOB_H;
    let bh = body_height(d.kind);
    let body = if bh > 0.0 {
        let r = Rect::from_min_size(Pos2::new(6.0, y + 2.0), Vec2::new(w - 12.0, bh));
        y += bh + 6.0;
        Some(r)
    } else {
        None
    };
    let io_top = y;
    let jcols = ((w - 4.0) / JACK_W).floor().max(1.0) as usize;
    let place = |n: usize, y0: f32| -> (Vec<Pos2>, f32) {
        let mut v = vec![];
        let x0 = 2.0 + (w - 4.0 - jcols as f32 * JACK_W) / 2.0;
        for i in 0..n {
            let (r, c) = (i / jcols, i % jcols);
            v.push(Pos2::new(x0 + c as f32 * JACK_W + JACK_W / 2.0, y0 + r as f32 * JACK_H + 13.0));
        }
        (v, y0 + n.div_ceil(jcols) as f32 * JACK_H)
    };
    let (inputs, y2) = place(d.inputs.len(), y + 2.0);
    let (outputs, y3) = place(d.outputs.len(), y2 + if d.inputs.is_empty() { 0.0 } else { 6.0 });
    Layout { size: Vec2::new(w, y3 + 4.0), knobs, body, inputs, outputs, io_top }
}

/// Row tops of the rack: each row is as tall as its tallest module.
fn row_tops(p: &Patch) -> Vec<f32> {
    let rows = p.modules.iter().map(|m| m.y.max(0) as usize).max().unwrap_or(0) + 2;
    let mut h = vec![120.0f32; rows];
    for m in &p.modules {
        if let Some(d) = modules::find(&m.kind) {
            let r = m.y.max(0) as usize;
            h[r] = h[r].max(layout(d).size.y);
        }
    }
    let mut tops = vec![0.0];
    for v in h {
        let last = *tops.last().unwrap();
        tops.push(last + v + ROW_GAP);
    }
    tops
}

// ------------------------------------------------------------------ the frame

fn draw(ctx: &egui::Context, setter: &ParamSetter, st: &mut UiState) {
    let gen = st.shared.generation.load(Ordering::Relaxed);
    if gen != st.gen {
        st.gen = gen;
        st.drag = None;
        st.moving = None;
    }
    // MIDI learn: the next controller moved is assigned
    let fresh = st.shared.learned.lock().take();
    if let Some(l) = fresh {
        st.last_cc = Some((l.channel, l.cc));
        if let Some(target) = st.learn.take() {
            let target = match target {
                Learn::Knob(m, k) => Target::Knob { module: m, knob: k },
                Learn::Macro(i) => Target::Macro { index: i },
            };
            let mut p = st.shared.patch.lock();
            p.mappings.retain(|x| !(x.cc == l.cc && x.channel == l.channel) && x.target != target);
            p.mappings.push(Mapping { channel: l.channel, cc: l.cc, target });
            drop(p);
            st.status = format!("Mapped CC {} on channel {}", l.cc, l.channel);
            st.shared.rebuild();
        }
    }
    computer_keyboard(ctx, st);

    egui::TopBottomPanel::top("top").frame(egui::Frame::new().fill(PANEL).inner_margin(6)).show(ctx, |ui| top_bar(ui, setter, st));
    egui::TopBottomPanel::bottom("keys").frame(egui::Frame::new().fill(PANEL).inner_margin(4)).show(ctx, |ui| keyboard(ui, st));
    if st.tab == Tab::Rack {
        egui::SidePanel::left("library").resizable(false).exact_width(210.0).frame(egui::Frame::new().fill(PANEL).inner_margin(6)).show(ctx, |ui| library(ui, st));
    }
    egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(4)).show(ctx, |ui| match st.tab {
        Tab::Rack => rack(ui, st),
        Tab::Matrix => matrix(ui, st),
        Tab::Presets => presets_tab(ui, st),
        Tab::Controllers => controllers_tab(ui, st),
        Tab::Help => help_tab(ui, st),
    });
}

fn top_bar(ui: &mut Ui, setter: &ParamSetter, st: &mut UiState) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("OUROBOROS SYNTH").strong().color(ACCENT).size(16.0));
        ui.separator();
        for (t, name) in [(Tab::Rack, "Rack"), (Tab::Matrix, "Patch matrix"), (Tab::Presets, "Presets"), (Tab::Controllers, "Controllers"), (Tab::Help, "Help")] {
            ui.selectable_value(&mut st.tab, t, name);
        }
        // in the app on Windows, with an ASIO driver installed
        ouroboros_asio::menu::audio(ui);
        ui.separator();
        let mut p = st.shared.patch.lock();
        let mut changed = false;
        ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(150.0));
        ui.label("Voices");
        changed |= ui.add(egui::DragValue::new(&mut p.voices).range(1..=16)).changed();
        changed |= ui.checkbox(&mut p.mono, "Mono").on_hover_text("One voice, last note wins").changed();
        if p.mono {
            changed |= ui.checkbox(&mut p.legato, "Legato").on_hover_text("Overlapping notes glide without a new attack").changed();
        }
        drop(p);
        if changed {
            st.shared.rebuild();
        }
        ui.separator();
        let clock = st.params.clock.value();
        egui::ComboBox::from_id_salt("clock").selected_text(if clock == ClockMode::Host { "Host clock" } else { "Internal clock" }).width(110.0).show_ui(ui, |ui| {
            for (m, n) in [(ClockMode::Host, "Host clock (runs on when stopped)"), (ClockMode::Internal, "Internal clock")] {
                if ui.selectable_label(clock == m, n).clicked() {
                    setter.begin_set_parameter(&st.params.clock);
                    setter.set_parameter(&st.params.clock, m);
                    setter.end_set_parameter(&st.params.clock);
                }
            }
        });
        let mut bpm = st.params.bpm.value();
        if ui.add(egui::DragValue::new(&mut bpm).range(30.0..=300.0).speed(0.2).suffix(" BPM")).changed() {
            setter.begin_set_parameter(&st.params.bpm);
            setter.set_parameter(&st.params.bpm, bpm);
            setter.end_set_parameter(&st.params.bpm);
        }
        let beat = f64::from_bits(st.shared.beat.load(Ordering::Relaxed));
        let flash = beat.rem_euclid(1.0) < 0.15;
        let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 5.0, if flash { ACCENT } else { Color32::from_gray(60) });
        ui.separator();
        if ui.button("Panic").on_hover_text("All notes off").clicked() {
            st.shared.panic.store(true, Ordering::Relaxed);
        }
        let peak = f32::from_bits(st.shared.peak.load(Ordering::Relaxed));
        let (r, _) = ui.allocate_exact_size(Vec2::new(60.0, 10.0), Sense::hover());
        ui.painter().rect_filled(r, 2.0, Color32::from_gray(30));
        let w = (peak.min(1.0)) * r.width();
        let col = if peak > 0.98 { Color32::from_rgb(230, 80, 80) } else { ACCENT };
        ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(w, r.height())), 2.0, col);
    });
    ui.horizontal(|ui| {
        let names = st.shared.patch.lock().macro_names.clone();
        let macros = st.params.macros();
        for i in 0..8 {
            let p = macros[i];
            let name = names.get(i).cloned().unwrap_or_else(|| format!("Macro {}", i + 1));
            let mut v = p.value();
            ui.vertical(|ui| {
                ui.set_width(110.0);
                let r = ui.add(egui::Slider::new(&mut v, 0.0..=1.0).show_value(false).text(RichText::new(&name).size(11.0)));
                if r.drag_started() {
                    setter.begin_set_parameter(p);
                }
                if r.changed() {
                    setter.set_parameter(p, v);
                }
                if r.drag_stopped() {
                    setter.end_set_parameter(p);
                }
                let learning = matches!(st.learn, Some(Learn::Macro(j)) if j == i);
                r.context_menu(|ui| {
                    if ui.button(if learning { "Cancel MIDI learn" } else { "MIDI learn" }).clicked() {
                        st.learn = if learning { None } else { Some(Learn::Macro(i)) };
                        ui.close_menu();
                    }
                });
            });
        }
        let mut vol = st.params.volume.value();
        ui.label("Volume");
        let r = ui.add(egui::Slider::new(&mut vol, 0.0..=1.0).show_value(false));
        if r.drag_started() {
            setter.begin_set_parameter(&st.params.volume);
        }
        if r.changed() {
            setter.set_parameter(&st.params.volume, vol);
        }
        if r.drag_stopped() {
            setter.end_set_parameter(&st.params.volume);
        }
    });
    let err = st.shared.error.lock().clone();
    if let Some(e) = err {
        ui.colored_label(Color32::from_rgb(240, 120, 120), format!("Patch problem: {e}"));
    } else if st.learn.is_some() {
        ui.colored_label(Color32::from_rgb(250, 210, 90), "MIDI learn: move a knob, fader or pad on your controller… (right-click again to cancel)");
    } else if !st.status.is_empty() {
        ui.label(RichText::new(&st.status).color(DIM));
    }
}

// ------------------------------------------------------------------ module library

fn library(ui: &mut Ui, st: &mut UiState) {
    ui.label(RichText::new("Modules").strong());
    ui.add(egui::TextEdit::singleline(&mut st.search).hint_text("Search…"));
    ui.label(RichText::new("Click to add to the rack").small().color(DIM));
    egui::ScrollArea::vertical().show(ui, |ui| {
        let q = st.search.to_lowercase();
        for cat in Category::ALL {
            let items: Vec<&&ModuleDesc> = modules::ALL
                .iter()
                .filter(|d| d.category == cat && (q.is_empty() || d.name.to_lowercase().contains(&q) || d.help.to_lowercase().contains(&q)))
                .collect();
            if items.is_empty() {
                continue;
            }
            egui::CollapsingHeader::new(RichText::new(cat.name()).color(category_color(cat))).default_open(!q.is_empty() || cat != Category::Utilities).show(ui, |ui| {
                for d in items {
                    let b = ui.add(egui::Button::new(d.name).min_size(Vec2::new(180.0, 0.0))).on_hover_text(d.help);
                    if b.clicked() {
                        let mut p = st.shared.patch.lock();
                        let (x, y) = free_spot(&p, d.width as i32);
                        if let Some(id) = p.add(d.kind, x, y) {
                            st.status = format!("Added {} (id {id})", d.name);
                        }
                        drop(p);
                        st.shared.rebuild();
                    }
                }
            });
        }
    });
}

const RACK_COLS: i32 = 24;

/// The first gap wide enough, row by row.
fn free_spot(p: &Patch, w: i32) -> (i32, i32) {
    for y in 0..200 {
        let mut used: Vec<(i32, i32)> = p
            .modules
            .iter()
            .filter(|m| m.y == y)
            .filter_map(|m| modules::find(&m.kind).map(|d| (m.x, m.x + d.width as i32)))
            .collect();
        used.sort();
        let mut x = 0;
        for (a, b) in used {
            if a - x >= w {
                return (x, y);
            }
            x = x.max(b);
        }
        if x + w <= RACK_COLS {
            return (x, y);
        }
    }
    (0, 200)
}

// ------------------------------------------------------------------ the rack

fn rack(ui: &mut Ui, st: &mut UiState) {
    let patch = st.shared.patch.lock().clone();
    let tops = row_tops(&patch);
    let displays: HashMap<u32, Vec<f32>> = st.shared.displays.lock().iter().cloned().collect();
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} modules · {} cables · {} modulations", patch.modules.len(), patch.cables.len(), patch.mods.len())).color(DIM));
        ui.separator();
        ui.label("Cables");
        ui.add(egui::Slider::new(&mut st.cable_alpha, 0.1..=1.0).show_value(false));
        ui.label(RichText::new("Drag between jacks to patch · drag a plugged input to move its cable · right-click a jack to unplug · right-click a knob to learn or modulate").small().color(DIM));
    });
    let content = Vec2::new(RACK_COLS as f32 * UNIT + 40.0, *tops.last().unwrap() + 200.0);
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        let (area, _) = ui.allocate_exact_size(content, Sense::hover());
        let o = area.min + Vec2::new(8.0, 8.0);
        let painter = ui.painter().clone();
        // grid lines for the rows
        for (i, t) in tops.iter().enumerate().take(tops.len() - 1) {
            painter.text(Pos2::new(o.x - 4.0, o.y + t + 2.0), Align2::RIGHT_TOP, format!("{}", i + 1), FontId::proportional(10.0), Color32::from_gray(60));
        }
        let mut jacks: HashMap<(u32, bool, usize), Pos2> = HashMap::new();
        let mut structural = false;
        let mut remove: Option<u32> = None;
        let mut duplicate: Option<u32> = None;
        for m in &patch.modules {
            let Some(d) = modules::find(&m.kind) else { continue };
            let lay = layout(d);
            let row = m.y.max(0) as usize;
            let origin = o + Vec2::new(m.x as f32 * UNIT, tops[row.min(tops.len() - 1)]);
            let rect = Rect::from_min_size(origin, lay.size);
            module_ui(ui, st, &patch, m, d, &lay, rect, &displays, &mut jacks, &mut structural, &mut remove, &mut duplicate);
        }
        // moving a module: snap to the grid under the pointer
        if let Some((id, grab)) = st.moving {
            if let Some(pos) = ui.ctx().pointer_latest_pos() {
                let tl = pos - grab;
                let x = ((tl.x - o.x) / UNIT).round().clamp(0.0, (RACK_COLS - 1) as f32) as i32;
                let rel = tl.y - o.y + 20.0;
                let y = tops.iter().position(|&t| t > rel).map(|i| i.saturating_sub(1)).unwrap_or(tops.len() - 2) as i32;
                if let Some(d) = patch.module(id).and_then(|m| modules::find(&m.kind)) {
                    let r = Rect::from_min_size(o + Vec2::new(x as f32 * UNIT, tops[y as usize]), Vec2::new(d.width as f32 * UNIT - 6.0, 60.0));
                    painter.rect_stroke(r, 4.0, Stroke::new(2.0_f32, ACCENT), StrokeKind::Outside);
                }
                if ui.input(|i| i.pointer.any_released()) {
                    if let Some(m) = st.shared.patch.lock().module_mut(id) {
                        m.x = x;
                        m.y = y.max(0);
                    }
                    st.moving = None;
                }
            }
        }
        // cables, over the modules
        let a = st.cable_alpha;
        for c in &patch.cables {
            let (Some(fm), Some(tm)) = (patch.module(c.from.0), patch.module(c.to.0)) else { continue };
            let (Some(fd), Some(td)) = (modules::find(&fm.kind), modules::find(&tm.kind)) else { continue };
            let (Some(fp), Some(tp)) = (fd.output(&c.from.1), td.input(&c.to.1)) else { continue };
            let (Some(&pa), Some(&pb)) = (jacks.get(&(c.from.0, true, fp)), jacks.get(&(c.to.0, false, tp))) else { continue };
            let col = cable_color(c.from.0, fp, a);
            draw_cable(&painter, pa, pb, col, 3.5 * c.amount.abs().clamp(0.4, 1.0));
        }
        // a cable being dragged
        if let Some(dr) = &st.drag {
            if let (Some(&p0), Some(ptr)) = (jacks.get(&(dr.module, dr.output, dr.port)), ui.ctx().pointer_latest_pos()) {
                draw_cable(&painter, p0, ptr, Color32::from_rgba_unmultiplied(255, 255, 255, 200), 3.0);
                if ui.input(|i| i.pointer.any_released()) {
                    // nearest opposite jack
                    let target = jacks
                        .iter()
                        .filter(|((_, out, _), _)| *out != dr.output)
                        .map(|(k, p)| (*k, p.distance(ptr)))
                        .filter(|(_, d)| *d < 16.0)
                        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
                    if let Some(((m2, _, p2), _)) = target {
                        let (from, to) = if dr.output { ((dr.module, dr.port), (m2, p2)) } else { ((m2, p2), (dr.module, dr.port)) };
                        let mut p = st.shared.patch.lock();
                        let fk = p.module(from.0).and_then(|m| modules::find(&m.kind)).map(|d| d.outputs[from.1].id);
                        let tk = p.module(to.0).and_then(|m| modules::find(&m.kind)).map(|d| d.inputs[to.1].id);
                        if let (Some(fk), Some(tk)) = (fk, tk) {
                            p.connect((from.0, fk), (to.0, tk), 1.0);
                            structural = true;
                        }
                    }
                    st.drag = None;
                }
            } else {
                st.drag = None;
            }
        }
        if let Some(id) = remove {
            st.shared.patch.lock().remove(id);
            structural = true;
        }
        if let Some(id) = duplicate {
            let mut p = st.shared.patch.lock();
            if let Some(m) = p.module(id).cloned() {
                let d = modules::find(&m.kind).unwrap();
                let (x, y) = free_spot(&p, d.width as i32);
                let nid = p.next_id();
                p.modules.push(ModuleInst { id: nid, x, y, ..m });
            }
            structural = true;
        }
        if structural {
            st.shared.rebuild();
        }
    });
}

fn draw_cable(p: &egui::Painter, a: Pos2, b: Pos2, col: Color32, w: f32) {
    let sag = 30.0 + a.distance(b) * 0.25;
    let pts = [a, a + Vec2::new(0.0, sag), b + Vec2::new(0.0, sag), b];
    p.add(Shape::CubicBezier(CubicBezierShape::from_points_stroke(pts, false, Color32::TRANSPARENT, Stroke::new(w + 2.0, Color32::from_black_alpha((col.a() as f32 * 0.6) as u8)))));
    p.add(Shape::CubicBezier(CubicBezierShape::from_points_stroke(pts, false, Color32::TRANSPARENT, Stroke::new(w, col))));
    p.circle_filled(a, 4.0, col);
    p.circle_filled(b, 4.0, col);
}

#[allow(clippy::too_many_arguments)]
fn module_ui(
    ui: &mut Ui,
    st: &mut UiState,
    patch: &Patch,
    m: &ModuleInst,
    d: &'static ModuleDesc,
    lay: &Layout,
    rect: Rect,
    displays: &HashMap<u32, Vec<f32>>,
    jacks: &mut HashMap<(u32, bool, usize), Pos2>,
    structural: &mut bool,
    remove: &mut Option<u32>,
    duplicate: &mut Option<u32>,
) {
    let painter = ui.painter().clone();
    let cat = category_color(d.category);
    painter.rect_filled(rect, 6.0, PANEL);
    painter.rect_stroke(rect, 6.0, Stroke::new(1.0_f32, Color32::from_gray(60)), StrokeKind::Inside);
    let head = Rect::from_min_size(rect.min, Vec2::new(rect.width(), HEADER));
    painter.rect_filled(head, CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, cat.gamma_multiply(0.55));
    let poly = patch.is_poly(m) && !patch.mono;
    let title = module_label(m, d);
    painter.text(head.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, &title, FontId::proportional(13.0), INK);
    if poly {
        painter.text(head.right_center() - Vec2::new(30.0, 0.0), Align2::RIGHT_CENTER, "POLY", FontId::proportional(9.0), Color32::from_rgb(255, 230, 150));
    }
    // drag the header to move the module
    let hr = ui.interact(Rect::from_min_size(head.min, Vec2::new(head.width() - 24.0, HEADER)), Id::new(("head", m.id)), Sense::click_and_drag());
    if hr.drag_started() {
        if let Some(p) = hr.interact_pointer_pos() {
            st.moving = Some((m.id, p - rect.min));
        }
    }
    let hr = hr.on_hover_text(d.help);
    let menu_rect = Rect::from_min_size(Pos2::new(head.max.x - 24.0, head.min.y + 1.0), Vec2::new(22.0, HEADER - 2.0));
    let mut menu = |ui: &mut Ui| {
        ui.set_max_width(320.0);
        ui.label(RichText::new(d.name).strong());
        ui.label(RichText::new(d.help).small());
        ui.separator();
        if ui.button("Rename…").clicked() {
            st.renaming = Some((m.id, module_label(m, d)));
            ui.close_menu();
        }
        if d.poly_switchable {
            let mut pl = patch.is_poly(m);
            if ui.checkbox(&mut pl, "Polyphonic (one per voice)").changed() {
                if let Some(mm) = st.shared.patch.lock().module_mut(m.id) {
                    mm.poly = Some(pl);
                }
                *structural = true;
            }
        }
        if matches!(d.kind, "granular" | "sampler") {
            if ui.button("Load a WAV sample…").clicked() {
                if let Some(f) = rfd::FileDialog::new().add_filter("WAV", &["wav", "WAV"]).pick_file() {
                    if let Some(mm) = st.shared.patch.lock().module_mut(m.id) {
                        mm.data = serde_json::json!({ "sample": f.to_string_lossy() });
                    }
                    *structural = true;
                }
                ui.close_menu();
            }
            if !m.data.is_null() && ui.button("Back to the built-in sound").clicked() {
                if let Some(mm) = st.shared.patch.lock().module_mut(m.id) {
                    mm.data = serde_json::Value::Null;
                }
                *structural = true;
                ui.close_menu();
            }
        }
        if d.kind == "beatpad" {
            ui.menu_button("Kit", |ui| {
                for k in synth_core::modules::drums::kit_names() {
                    if ui.button(&k).clicked() {
                        if let Some(mm) = st.shared.patch.lock().module_mut(m.id) {
                            mm.data = serde_json::json!({ "kit": k });
                        }
                        *structural = true;
                        ui.close_menu();
                    }
                }
            });
        }
        if ui.button("Duplicate").clicked() {
            *duplicate = Some(m.id);
            ui.close_menu();
        }
        if ui.button(RichText::new("Delete").color(Color32::from_rgb(240, 120, 120))).clicked() {
            *remove = Some(m.id);
            ui.close_menu();
        }
    };
    hr.context_menu(&mut menu);
    ui.allocate_new_ui(UiBuilder::new().max_rect(menu_rect), |ui| {
        ui.menu_button("…", &mut menu);
    });
    // rename box
    if let Some((rid, mut text)) = st.renaming.take() {
        if rid == m.id {
            let r = ui.put(Rect::from_min_size(head.min + Vec2::new(4.0, 2.0), Vec2::new(head.width() - 40.0, HEADER - 4.0)), egui::TextEdit::singleline(&mut text));
            r.request_focus();
            if r.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if let Some(mm) = st.shared.patch.lock().module_mut(m.id) {
                    mm.label = if text.trim() == d.name { String::new() } else { text.trim().to_string() };
                }
            } else {
                st.renaming = Some((rid, text));
            }
        } else {
            st.renaming = Some((rid, text));
        }
    }

    // knobs
    for (k, kd) in d.knobs.iter().enumerate() {
        let r = lay.knobs[k].translate(rect.min.to_vec2());
        let v = m.knobs.get(kd.id).copied().unwrap_or(kd.default);
        let modded = patch.mods.iter().any(|c| c.to.0 == m.id && c.to.1 == kd.id);
        let mapped = patch.mappings.iter().any(|x| matches!(&x.target, Target::Knob { module, knob } if *module == m.id && knob == kd.id));
        let learning = matches!(&st.learn, Some(Learn::Knob(mm, kk)) if *mm == m.id && kk == kd.id);
        let (resp, newv) = knob_widget(ui, Id::new(("knob", m.id, k)), r, kd, v, modded, mapped, learning);
        if let Some(nv) = newv {
            st.shared.set_knob(m.id, k, kd.id, nv);
        }
        resp.context_menu(|ui| {
            ui.label(RichText::new(format!("{} · {}", kd.name, kd.format(v))).strong());
            if ui.button(if learning { "Cancel MIDI learn" } else { "MIDI learn" }).clicked() {
                st.learn = if learning { None } else { Some(Learn::Knob(m.id, kd.id.to_string())) };
                ui.close_menu();
            }
            if mapped && ui.button("Forget its controller").clicked() {
                st.shared.patch.lock().mappings.retain(|x| !matches!(&x.target, Target::Knob { module, knob } if *module == m.id && knob == kd.id));
                *structural = true;
                ui.close_menu();
            }
            if ui.button("Reset to default").clicked() {
                st.shared.set_knob(m.id, k, kd.id, kd.default);
                ui.close_menu();
            }
            ui.separator();
            ui.menu_button("Modulate from…", |ui| {
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for sm in &patch.modules {
                        let Some(sd) = modules::find(&sm.kind) else { continue };
                        if sd.outputs.is_empty() {
                            continue;
                        }
                        ui.menu_button(module_label(sm, sd), |ui| {
                            for o in sd.outputs {
                                if ui.button(o.name).clicked() {
                                    st.shared.patch.lock().modulate((sm.id, o.id), (m.id, kd.id), 0.5);
                                    *structural = true;
                                    ui.close_menu();
                                }
                            }
                        });
                    }
                });
            });
            let here: Vec<_> = patch.mods.iter().filter(|c| c.to.0 == m.id && c.to.1 == kd.id).cloned().collect();
            for c in here {
                let src = patch.module(c.from.0).and_then(|sm| modules::find(&sm.kind).map(|sd| format!("{} · {}", module_label(sm, sd), c.from.1))).unwrap_or_default();
                ui.horizontal(|ui| {
                    let mut a = c.amount;
                    ui.label(&src);
                    if ui.add(egui::Slider::new(&mut a, -1.0..=1.0)).changed() {
                        st.shared.patch.lock().modulate((c.from.0, &c.from.1), (c.to.0, &c.to.1), a);
                        *structural = true;
                    }
                    if ui.button("x").clicked() {
                        st.shared.patch.lock().mods.retain(|x| x != &c);
                        *structural = true;
                    }
                });
            }
        });
    }

    // module bodies
    if let Some(b) = lay.body {
        let b = b.translate(rect.min.to_vec2());
        let disp = displays.get(&m.id);
        match d.kind {
            "stepseq" => stepseq_body(ui, st, m, b, disp.and_then(|v| v.first()).map(|&x| x as usize), structural),
            "scope" => {
                painter.rect_filled(b, 3.0, Color32::from_rgb(10, 14, 12));
                if let Some(v) = disp {
                    let n = v.len() / 2;
                    for (tr, col) in [(0usize, Color32::from_rgb(120, 230, 160)), (1, Color32::from_rgb(230, 190, 110))] {
                        let pts: Vec<Pos2> = (0..n)
                            .map(|i| Pos2::new(b.min.x + b.width() * i as f32 / (n - 1).max(1) as f32, b.center().y - v[tr * n + i].clamp(-1.2, 1.2) * b.height() * 0.4))
                            .collect();
                        painter.add(Shape::line(pts, Stroke::new(1.5_f32, col)));
                    }
                }
            }
            "tuner" => {
                let hz = disp.and_then(|v| v.first()).copied().unwrap_or(0.0);
                let text = if hz > 10.0 {
                    let semis = 12.0 * (hz / 440.0).log2() + 69.0;
                    let n = semis.round();
                    let cents = ((semis - n) * 100.0).round();
                    format!("{}  {:+}¢  {:.1} Hz", note_name(n as i32), cents, hz)
                } else {
                    "—".into()
                };
                painter.text(b.center(), Align2::CENTER_CENTER, text, FontId::monospace(15.0), ACCENT);
            }
            "output" => {
                let pk = disp.and_then(|v| v.first()).copied().unwrap_or(0.0);
                painter.rect_filled(b, 2.0, Color32::from_gray(25));
                painter.rect_filled(Rect::from_min_size(b.min, Vec2::new(b.width() * pk.min(1.0), b.height())), 2.0, if pk > 0.98 { Color32::RED } else { ACCENT });
            }
            "granular" | "sampler" => {
                let s = m.data.get("sample").and_then(|v| v.as_str()).map(|p| std::path::Path::new(p).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()).unwrap_or_else(|| "built-in sound (… menu to load a WAV)".into());
                painter.text(b.left_center(), Align2::LEFT_CENTER, s, FontId::proportional(11.0), DIM);
            }
            "beatpad" => {
                let k = m.data.get("kit").and_then(|v| v.as_str()).unwrap_or("TR-808 style").to_string();
                painter.text(b.left_center(), Align2::LEFT_CENTER, format!("Kit: {k}  (… menu to change)"), FontId::proportional(11.0), DIM);
            }
            _ => {}
        }
    }

    // jacks
    if !(d.inputs.is_empty() && d.outputs.is_empty()) {
        let y = rect.min.y + lay.io_top;
        painter.line_segment([Pos2::new(rect.min.x + 6.0, y), Pos2::new(rect.max.x - 6.0, y)], Stroke::new(1.0_f32, Color32::from_gray(55)));
    }
    for (output, ports, poss) in [(false, d.inputs, &lay.inputs), (true, d.outputs, &lay.outputs)] {
        for (i, pd) in ports.iter().enumerate() {
            let c = rect.min + poss[i].to_vec2();
            jacks.insert((m.id, output, i), c);
            let col = signal_color(pd.signal);
            if output {
                painter.rect_filled(Rect::from_center_size(c, Vec2::splat(20.0)), 4.0, Color32::from_gray(70));
            }
            painter.circle_filled(c, 7.5, Color32::from_gray(20));
            painter.circle_stroke(c, 7.5, Stroke::new(2.0_f32, col));
            painter.circle_filled(c, 3.0, Color32::from_gray(5));
            painter.text(c + Vec2::new(0.0, 12.0), Align2::CENTER_TOP, pd.name, FontId::proportional(9.5), if output { INK } else { DIM });
            let r = ui.interact(Rect::from_center_size(c, Vec2::splat(18.0)), Id::new(("jack", m.id, output, i)), Sense::click_and_drag());
            if r.hovered() {
                painter.circle_stroke(c, 10.0, Stroke::new(1.5_f32, Color32::WHITE));
            }
            if r.drag_started() {
                let plugged: Vec<_> = if output {
                    vec![]
                } else {
                    patch.cables.iter().filter(|cb| cb.to.0 == m.id && cb.to.1 == pd.id).cloned().collect()
                };
                if let (Some(cb), false) = (plugged.last(), ui.input(|i| i.modifiers.shift)) {
                    // pick the cable up by its plugged end and carry it elsewhere
                    let mut p = st.shared.patch.lock();
                    p.disconnect(&cb.from, &cb.to);
                    let src = p.module(cb.from.0).and_then(|sm| modules::find(&sm.kind)).and_then(|sd| sd.output(&cb.from.1));
                    drop(p);
                    if let Some(sp) = src {
                        st.drag = Some(Drag { module: cb.from.0, port: sp, output: true });
                    }
                    *structural = true;
                } else {
                    st.drag = Some(Drag { module: m.id, port: i, output });
                }
            }
            let tip = format!("{} ({:?}){}", pd.name, pd.signal, if output { " — output" } else { " — input" });
            let r = r.on_hover_text(tip);
            r.context_menu(|ui| {
                let conns: Vec<_> = patch
                    .cables
                    .iter()
                    .filter(|cb| if output { cb.from.0 == m.id && cb.from.1 == pd.id } else { cb.to.0 == m.id && cb.to.1 == pd.id })
                    .cloned()
                    .collect();
                if conns.is_empty() {
                    ui.label("Nothing plugged in");
                }
                for cb in conns {
                    let other = if output { &cb.to } else { &cb.from };
                    let name = patch.module(other.0).and_then(|om| modules::find(&om.kind).map(|od| module_label(om, od))).unwrap_or_default();
                    ui.horizontal(|ui| {
                        let mut a = cb.amount;
                        ui.label(format!("{} · {}", name, other.1));
                        if ui.add(egui::Slider::new(&mut a, -2.0..=2.0).text("amount")).changed() {
                            st.shared.patch.lock().connect((cb.from.0, &cb.from.1), (cb.to.0, &cb.to.1), a);
                            *structural = true;
                        }
                        if ui.button("Unplug").clicked() {
                            st.shared.patch.lock().disconnect(&cb.from, &cb.to);
                            *structural = true;
                        }
                    });
                }
            });
        }
    }
}

/// A rotary knob (or a switch). Returns the response and a new value if it moved.
#[allow(clippy::too_many_arguments)]
fn knob_widget(ui: &mut Ui, id: Id, r: Rect, k: &Knob, v: f32, modded: bool, mapped: bool, learning: bool) -> (egui::Response, Option<f32>) {
    let p = ui.painter().clone();
    let resp = ui.interact(r.shrink(2.0), id, Sense::click_and_drag());
    let mut out = None;
    if k.is_switch() {
        let br = Rect::from_center_size(r.center() - Vec2::new(0.0, 6.0), Vec2::new(r.width() - 6.0, 22.0));
        p.rect_filled(br, 4.0, if resp.hovered() { PANEL_HI } else { Color32::from_gray(28) });
        p.text(br.center(), Align2::CENTER_CENTER, k.format(v), FontId::proportional(10.5), INK);
        p.text(Pos2::new(r.center().x, r.max.y - 12.0), Align2::CENTER_CENTER, k.name, FontId::proportional(9.5), DIM);
        if resp.clicked() {
            let n = k.choices.len() as f32;
            out = Some((v.round() + 1.0) % n);
        }
        if resp.hovered() {
            let s = ui.input(|i| i.raw_scroll_delta.y);
            if s.abs() > 0.5 {
                let n = k.choices.len() as f32;
                out = Some((v.round() + if s > 0.0 { 1.0 } else { -1.0 }).rem_euclid(n));
            }
        }
    } else {
        let c = r.center() - Vec2::new(0.0, 7.0);
        let rad = 15.0;
        let norm = k.to_norm(v);
        let a0 = PI * 0.75;
        let sweep = PI * 1.5;
        let arc = |from: f32, to: f32, col: Color32, w: f32| {
            let n = 24;
            let pts: Vec<Pos2> = (0..=n)
                .map(|i| {
                    let a = a0 + sweep * (from + (to - from) * i as f32 / n as f32);
                    c + Vec2::new(a.cos(), a.sin()) * rad
                })
                .collect();
            p.add(Shape::line(pts, Stroke::new(w, col)));
        };
        p.circle_filled(c, rad - 3.0, if resp.hovered() || resp.dragged() { PANEL_HI } else { Color32::from_gray(30) });
        arc(0.0, 1.0, Color32::from_gray(55), 3.0);
        let col = if learning { Color32::from_rgb(250, 210, 90) } else if modded { Color32::from_rgb(150, 220, 255) } else { ACCENT };
        let zero = if k.min < 0.0 && k.max > 0.0 && !k.log { k.to_norm(0.0) } else { 0.0 };
        arc(zero.min(norm), zero.max(norm), col, 3.0);
        let a = a0 + sweep * norm;
        p.line_segment([c, c + Vec2::new(a.cos(), a.sin()) * (rad - 4.0)], Stroke::new(2.0_f32, INK));
        if mapped {
            p.text(c + Vec2::new(rad, -rad), Align2::CENTER_CENTER, "M", FontId::proportional(8.0), Color32::from_rgb(250, 210, 90));
        }
        let label = if resp.dragged() || resp.hovered() { k.format(v) } else { k.name.to_string() };
        p.text(Pos2::new(r.center().x, r.max.y - 11.0), Align2::CENTER_CENTER, label, FontId::proportional(9.5), if resp.dragged() { INK } else { DIM });
        if resp.dragged() {
            let fine = ui.input(|i| i.modifiers.shift);
            let dy = -resp.drag_delta().y / if fine { 800.0 } else { 160.0 };
            if dy != 0.0 {
                out = Some(k.from_norm(norm + dy));
            }
        }
        if resp.double_clicked() {
            out = Some(k.default);
        }
        if resp.hovered() {
            let s = ui.input(|i| i.raw_scroll_delta.y);
            if s.abs() > 0.5 {
                out = Some(k.from_norm(norm + s.signum() * 0.02));
            }
        }
    }
    (resp, out)
}

fn stepseq_body(ui: &mut Ui, st: &mut UiState, m: &ModuleInst, b: Rect, cur: Option<usize>, structural: &mut bool) {
    use synth_core::modules::sequencing::{default_steps, Step};
    let mut steps: Vec<Step> = m.data.get("steps").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_else(default_steps);
    steps.resize(16, Step { note: 0, on: false, accent: false, tie: false });
    let len = m.knobs.get("length").copied().unwrap_or(16.0).round() as usize;
    let p = ui.painter().clone();
    let w = b.width() / 16.0;
    let mut changed = false;
    for (i, s) in steps.iter_mut().enumerate() {
        let r = Rect::from_min_size(Pos2::new(b.min.x + i as f32 * w, b.min.y), Vec2::new(w - 2.0, b.height()));
        let active = i < len;
        let bg = if Some(i) == cur { Color32::from_rgb(70, 90, 80) } else if i % 4 == 0 { Color32::from_gray(38) } else { Color32::from_gray(30) };
        p.rect_filled(r, 2.0, if active { bg } else { Color32::from_gray(20) });
        // note bar
        let h = ((s.note + 24) as f32 / 48.0).clamp(0.0, 1.0) * (r.height() - 30.0);
        let bar = Rect::from_min_max(Pos2::new(r.min.x + 3.0, r.max.y - 26.0 - h), Pos2::new(r.max.x - 3.0, r.max.y - 26.0));
        p.rect_filled(bar, 1.0, if s.on { Color32::from_rgb(150, 110, 210) } else { Color32::from_gray(55) });
        p.text(Pos2::new(r.center().x, r.max.y - 20.0), Align2::CENTER_CENTER, note_name(60 + s.note), FontId::proportional(8.0), DIM);
        let dot = Rect::from_center_size(Pos2::new(r.center().x, r.max.y - 8.0), Vec2::new(w - 8.0, 8.0));
        p.rect_filled(dot, 2.0, if s.on { if s.accent { Color32::from_rgb(250, 120, 90) } else { ACCENT } } else { Color32::from_gray(50) });
        if s.tie {
            p.text(Pos2::new(r.max.x - 2.0, r.min.y + 6.0), Align2::RIGHT_CENTER, "tie", FontId::proportional(10.0), INK);
        }
        let resp = ui.interact(r, Id::new(("step", m.id, i)), Sense::click_and_drag()).on_hover_text("Drag: note · click: on/off · right-click: accent · shift-click: tie");
        if resp.dragged() {
            let dy = -resp.drag_delta().y / 6.0;
            if dy.abs() >= 1.0 {
                s.note = (s.note + dy.round() as i32).clamp(-24, 24);
                changed = true;
            }
        }
        if resp.clicked() {
            if ui.input(|i| i.modifiers.shift) {
                s.tie = !s.tie;
            } else {
                s.on = !s.on;
            }
            changed = true;
        }
        if resp.secondary_clicked() {
            s.accent = !s.accent;
            changed = true;
        }
    }
    if changed {
        if let Some(mm) = st.shared.patch.lock().module_mut(m.id) {
            mm.data = serde_json::json!({ "steps": steps });
        }
        *structural = true;
    }
}

// ------------------------------------------------------------------ matrix

fn matrix(ui: &mut Ui, st: &mut UiState) {
    let patch = st.shared.patch.lock().clone();
    let mut outs = vec![];
    let mut ins = vec![];
    for m in &patch.modules {
        let Some(d) = modules::find(&m.kind) else { continue };
        for (i, p) in d.outputs.iter().enumerate() {
            outs.push((m.id, i, p.id, format!("{} · {}", module_label(m, d), p.name), p.signal));
        }
        for (i, p) in d.inputs.iter().enumerate() {
            ins.push((m.id, i, p.id, format!("{} · {}", module_label(m, d), p.name), p.signal));
        }
    }
    let mut structural = false;
    ui.label(RichText::new("Every output (rows) against every input (columns). Click a cell to connect at full strength, drag up or down to set the amount (negative inverts), right-click to disconnect. It's the same patch as the rack.").color(DIM));
    egui::ScrollArea::both().id_salt("matrix").max_height(ui.available_height() * 0.62).auto_shrink([false, false]).show(ui, |ui| {
        let cell = 20.0;
        let left = 210.0;
        let top = 140.0;
        let size = Vec2::new(left + ins.len() as f32 * cell + 20.0, top + outs.len() as f32 * cell + 20.0);
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        let p = ui.painter().clone();
        for (j, (_, _, _, name, sig)) in ins.iter().enumerate() {
            let x = area.min.x + left + j as f32 * cell + cell / 2.0;
            let g = ui.fonts(|f| f.layout_no_wrap(name.clone(), FontId::proportional(10.0), signal_color(*sig)));
            p.add(egui::epaint::TextShape::new(Pos2::new(x - 6.0, area.min.y + top - 4.0), g, INK).with_angle(-PI / 2.0));
        }
        for (i, (oid, _, oport, name, sig)) in outs.iter().enumerate() {
            let y = area.min.y + top + i as f32 * cell;
            p.text(Pos2::new(area.min.x + left - 6.0, y + cell / 2.0), Align2::RIGHT_CENTER, name, FontId::proportional(10.0), signal_color(*sig));
            for (j, (iid, _, iport, _, _)) in ins.iter().enumerate() {
                let r = Rect::from_min_size(Pos2::new(area.min.x + left + j as f32 * cell, y), Vec2::splat(cell - 2.0));
                let cable = patch.cables.iter().find(|c| c.from.0 == *oid && c.from.1 == *oport && c.to.0 == *iid && c.to.1 == *iport);
                let bg = if (i + j) % 2 == 0 { Color32::from_gray(28) } else { Color32::from_gray(33) };
                p.rect_filled(r, 2.0, bg);
                if let Some(c) = cable {
                    let col = if c.amount >= 0.0 { ACCENT } else { Color32::from_rgb(240, 130, 110) };
                    p.circle_filled(r.center(), 2.0 + 6.0 * c.amount.abs().min(1.0), col);
                }
                let resp = ui.interact(r, Id::new(("mx", *oid, oport, *iid, iport)), Sense::click_and_drag());
                if resp.hovered() {
                    p.rect_stroke(r, 2.0, Stroke::new(1.0_f32, Color32::WHITE), StrokeKind::Inside);
                    let a = cable.map(|c| c.amount).unwrap_or(0.0);
                    resp.clone().on_hover_text(format!("{}\nto {}\namount {:.2}", outs[i].3, ins[j].3, a));
                }
                if resp.clicked() && cable.is_none() {
                    st.shared.patch.lock().connect((*oid, oport), (*iid, iport), 1.0);
                    structural = true;
                }
                if resp.dragged() {
                    let a = cable.map(|c| c.amount).unwrap_or(0.0) - resp.drag_delta().y / 100.0;
                    st.shared.patch.lock().connect((*oid, oport), (*iid, iport), a.clamp(-2.0, 2.0));
                    structural = true;
                }
                if resp.secondary_clicked() {
                    if let Some(c) = cable {
                        st.shared.patch.lock().disconnect(&c.from, &c.to);
                        structural = true;
                    }
                }
            }
        }
    });
    ui.separator();
    ui.label(RichText::new("Modulation onto knobs").strong());
    ui.label(RichText::new("Any output can turn any knob. Amount is how far, as a share of the knob's whole range (negative turns it down).").color(DIM));
    egui::ScrollArea::vertical().id_salt("mods").show(ui, |ui| {
        let name_of = |id: u32| patch.module(id).and_then(|m| modules::find(&m.kind).map(|d| module_label(m, d))).unwrap_or_default();
        egui::Grid::new("modgrid").striped(true).show(ui, |ui| {
            for c in &patch.mods {
                ui.label(format!("{} · {}", name_of(c.from.0), c.from.1));
                ui.label("to");
                let kn = patch.module(c.to.0).and_then(|m| modules::find(&m.kind)).and_then(|d| d.knobs.iter().find(|k| k.id == c.to.1)).map(|k| k.name).unwrap_or("");
                ui.label(format!("{} · {}", name_of(c.to.0), kn));
                let mut a = c.amount;
                if ui.add(egui::Slider::new(&mut a, -1.0..=1.0)).changed() {
                    st.shared.patch.lock().modulate((c.from.0, &c.from.1), (c.to.0, &c.to.1), a);
                    structural = true;
                }
                if ui.button("Remove").clicked() {
                    st.shared.patch.lock().mods.retain(|x| x != c);
                    structural = true;
                }
                ui.end_row();
            }
        });
        // add a new one
        let knob_mods: Vec<&ModuleInst> = patch.modules.iter().filter(|m| modules::find(&m.kind).is_some_and(|d| !d.knobs.is_empty())).collect();
        if outs.is_empty() || knob_mods.is_empty() {
            return;
        }
        ui.horizontal(|ui| {
            let (so, dm, dk, amt) = &mut st.add_mod;
            *so = (*so).min(outs.len() - 1);
            *dm = (*dm).min(knob_mods.len() - 1);
            egui::ComboBox::from_id_salt("addsrc").selected_text(&outs[*so].3).width(220.0).show_ui(ui, |ui| {
                for (i, o) in outs.iter().enumerate() {
                    ui.selectable_value(so, i, &o.3);
                }
            });
            ui.label("to");
            let dmod = knob_mods[*dm];
            let dd = modules::find(&dmod.kind).unwrap();
            egui::ComboBox::from_id_salt("adddst").selected_text(module_label(dmod, dd)).width(160.0).show_ui(ui, |ui| {
                for (i, m) in knob_mods.iter().enumerate() {
                    let d = modules::find(&m.kind).unwrap();
                    ui.selectable_value(dm, i, module_label(m, d));
                }
            });
            *dk = (*dk).min(dd.knobs.len() - 1);
            egui::ComboBox::from_id_salt("addknob").selected_text(dd.knobs[*dk].name).width(120.0).show_ui(ui, |ui| {
                for (i, k) in dd.knobs.iter().enumerate() {
                    ui.selectable_value(dk, i, k.name);
                }
            });
            ui.add(egui::Slider::new(amt, -1.0..=1.0));
            if ui.button("Add").clicked() {
                let (oid, _, oport, _, _) = &outs[*so];
                st.shared.patch.lock().modulate((*oid, oport), (dmod.id, dd.knobs[*dk].id), *amt);
                structural = true;
            }
        });
    });
    if structural {
        st.shared.rebuild();
    }
}

// ------------------------------------------------------------------ presets

fn patches_dir() -> std::path::PathBuf {
    crate::platform::data_home().join("ouroboros-synth").join("patches")
}

fn user_patches() -> Vec<(String, std::path::PathBuf)> {
    let mut v: Vec<_> = std::fs::read_dir(patches_dir())
        .map(|r| {
            r.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .map(|p| (p.file_stem().unwrap_or_default().to_string_lossy().to_string(), p))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn load_patch(st: &mut UiState, p: Patch) {
    st.status = format!("Loaded “{}”", p.name);
    let n = p.macro_names.len();
    *st.shared.patch.lock() = p;
    let _ = n;
    st.shared.rebuild();
}

fn presets_tab(ui: &mut Ui, st: &mut UiState) {
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        ui.heading("Preset voices");
        ui.label(RichText::new("Complete patches built from the rack's modules. Load one, then open it up in the Rack and repatch it. Most put their main knobs on the macros.").color(DIM));
        egui::ScrollArea::vertical().id_salt("factory").show(ui, |ui| {
            for p in presets::all() {
                egui::Frame::new().fill(PANEL).corner_radius(6).inner_margin(8).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&p.name).strong().size(14.0));
                        ui.label(RichText::new(&p.category).color(ACCENT).small());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Load").clicked() {
                                load_patch(st, p.clone());
                            }
                        });
                    });
                    ui.label(RichText::new(&p.notes).small());
                });
                ui.add_space(4.0);
            }
        });
        let ui = &mut cols[1];
        ui.heading("Your patches");
        ui.label(RichText::new(format!("Saved in {}", patches_dir().display())).small().color(DIM));
        ui.horizontal(|ui| {
            if st.save_name.is_empty() {
                st.save_name = st.shared.patch.lock().name.clone();
            }
            ui.add(egui::TextEdit::singleline(&mut st.save_name).desired_width(200.0));
            if ui.button("Save").clicked() {
                let name: String = st.save_name.chars().filter(|c| c.is_alphanumeric() || " -_.".contains(*c)).collect::<String>().trim().to_string();
                if !name.is_empty() {
                    let _ = std::fs::create_dir_all(patches_dir());
                    let mut p = st.shared.patch.lock();
                    p.name = name.clone();
                    let path = patches_dir().join(format!("{name}.json"));
                    match std::fs::write(&path, p.to_json()) {
                        Ok(_) => st.status = format!("Saved “{name}”"),
                        Err(e) => st.status = format!("Couldn't save: {e}"),
                    }
                }
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Import a patch file…").clicked() {
                if let Some(f) = rfd::FileDialog::new().add_filter("Ouroboros Synth patch", &["json"]).pick_file() {
                    match std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|t| Patch::from_json(&t)) {
                        Ok(p) => load_patch(st, p),
                        Err(e) => st.status = format!("Couldn't open it: {e}"),
                    }
                }
            }
            if ui.button("Export this patch…").clicked() {
                let name = st.shared.patch.lock().name.clone();
                if let Some(f) = rfd::FileDialog::new().set_file_name(format!("{name}.json")).save_file() {
                    let text = st.shared.patch.lock().to_json();
                    st.status = match std::fs::write(&f, text) {
                        Ok(_) => format!("Exported to {}", f.display()),
                        Err(e) => format!("Couldn't export: {e}"),
                    };
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().id_salt("user").show(ui, |ui| {
            let list = user_patches();
            if list.is_empty() {
                ui.label(RichText::new("Nothing saved yet.").color(DIM));
            }
            for (name, path) in list {
                ui.horizontal(|ui| {
                    ui.label(&name);
                    if ui.button("Load").clicked() {
                        match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| Patch::from_json(&t)) {
                            Ok(p) => load_patch(st, p),
                            Err(e) => st.status = format!("Couldn't load it: {e}"),
                        }
                    }
                    if st.confirm_delete.as_deref() == Some(&name) {
                        if ui.button(RichText::new("Really delete").color(Color32::from_rgb(240, 120, 120))).clicked() {
                            let _ = std::fs::remove_file(&path);
                            st.confirm_delete = None;
                        }
                        if ui.button("Keep").clicked() {
                            st.confirm_delete = None;
                        }
                    } else if ui.button("Delete").clicked() {
                        st.confirm_delete = Some(name.clone());
                    }
                });
            }
        });
    });
}

// ------------------------------------------------------------------ controllers

const MAP_LIBRARY: &str = "https://williammaitland.net/controller-maps";

fn controllers_tab(ui: &mut Ui, st: &mut UiState) {
    ui.heading("Controllers");
    let connect = if cfg!(target_os = "linux") { "connect it to Ouroboros Synth in qpwgraph (or route it with Ouroboros MIDI Bridge)" } else { "just plug it in" };
    ui.label(RichText::new(format!("Any class-compliant MIDI keyboard or controller plays the synth. In your DAW, put it on the track's input; in the app, {connect}. Then apply a ready-made map, or right-click any knob or macro and choose MIDI learn.")).color(DIM));
    ui.add_space(6.0);
    let mut structural = false;
    ui.horizontal_wrapped(|ui| {
        for c in Controller::ALL {
            egui::Frame::new().fill(PANEL).corner_radius(6).inner_margin(10).show(ui, |ui| {
                ui.set_width(380.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(c.name()).strong().size(15.0));
                    ui.label(RichText::new(c.describe()).small());
                    if ui.button("Apply to this patch").clicked() {
                        presets::apply_controller(&mut st.shared.patch.lock(), c);
                        st.status = format!("{} mapped", c.name());
                        structural = true;
                    }
                });
            });
        }
    });
    ui.add_space(8.0);
    if let Some((ch, cc)) = st.last_cc {
        ui.label(format!("Last controller moved: CC {cc} on channel {ch}"));
    }
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Any other controller:").strong()).on_hover_text("Or right-click a macro or a knob and choose MIDI learn");
        if ui.button("Import a map…").on_hover_text("Its macro and volume controls go on this patch").clicked() {
            if let Some(f) = rfd::FileDialog::new().add_filter("Controller map", &["json"]).pick_file() {
                st.status = match std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|t| MapFile::parse(&t)) {
                    Ok(m) => {
                        m.apply(&mut st.shared.patch.lock());
                        structural = true;
                        format!("{} controls mapped", m.bindings.len())
                    }
                    Err(e) => format!("Couldn't import that map: {e}"),
                };
            }
        }
        if ui.button("Export this map…").on_hover_text("Saves this patch's macro and volume controls as a file. Mappings onto a module's knobs stay with the patch.").clicked() {
            let (m, others) = MapFile::from_patch(&st.shared.patch.lock(), format!("Ouroboros Synth {}", env!("CARGO_PKG_VERSION")));
            if m.bindings.is_empty() {
                st.status = "This patch has no macro or volume mappings to export".into();
            } else if let Some(f) = rfd::FileDialog::new().set_file_name("ouroboros-synth-map.json").add_filter("Controller map", &["json"]).save_file() {
                let text = serde_json::to_string_pretty(&m).unwrap_or_default();
                st.status = match std::fs::write(&f, text) {
                    Ok(_) if others > 0 => format!("Exported {} controls. {others} on modules' knobs stay with the patch.", m.bindings.len()),
                    Ok(_) => format!("Exported {} controls", m.bindings.len()),
                    Err(e) => format!("Couldn't export: {e}"),
                };
            }
        }
        if ui.button("Find a map…").on_hover_text("Opens the controller map library on williammaitland.net. Download a map there, then import it.").clicked() {
            crate::platform::open(format!("{MAP_LIBRARY}?app=ouroboros-synth"));
        }
        if ui.button("Share your map…").on_hover_text("Export your map first, then upload it on the page this opens").clicked() {
            crate::platform::open(format!("{MAP_LIBRARY}#share"));
        }
    });
    ui.add_space(6.0);
    ui.label(RichText::new("Mappings on this patch").strong());
    let patch = st.shared.patch.lock().clone();
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("maps").striped(true).show(ui, |ui| {
            ui.label(RichText::new("Channel").color(DIM));
            ui.label(RichText::new("CC").color(DIM));
            ui.label(RichText::new("Controls").color(DIM));
            ui.end_row();
            for mp in &patch.mappings {
                ui.label(if mp.channel == 0 { "any".to_string() } else { mp.channel.to_string() });
                ui.label(mp.cc.to_string());
                let what = match &mp.target {
                    Target::Knob { module, knob } => patch
                        .module(*module)
                        .and_then(|m| modules::find(&m.kind).map(|d| format!("{} · {}", module_label(m, d), d.knobs.iter().find(|k| k.id == knob).map(|k| k.name).unwrap_or(knob))))
                        .unwrap_or_default(),
                    Target::Macro { index } => patch.macro_names.get(*index).cloned().unwrap_or_else(|| format!("Macro {}", index + 1)),
                    Target::Volume => "Volume".into(),
                };
                ui.label(what);
                if ui.button("Remove").clicked() {
                    st.shared.patch.lock().mappings.retain(|x| x != mp);
                    structural = true;
                }
                ui.end_row();
            }
        });
    });
    if structural {
        st.shared.rebuild();
    }
}

// ------------------------------------------------------------------ help

fn help_tab(ui: &mut Ui, st: &mut UiState) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.heading("Ouroboros Synth");
        ui.label("A modular synth room: every module's outputs can go into any input, and onto any knob. Nothing is wired for you except in the presets, so any patch can become any instrument.");
        ui.add_space(6.0);
        for (h, t) in [
            ("Patching", "Drag from an output (square) to an input (round), or the other way. Drag a plugged-in input to move its cable; shift-drag adds another cable to it. Right-click a jack to set a cable's amount or unplug it. Jack colours: yellow audio, blue pitch (1 V/oct), red gates, green modulation. Cables may loop back on themselves; feedback runs one sample late."),
            ("Knobs", "Drag up and down (shift for fine), scroll, or double-click to reset. Right-click a knob for MIDI learn, to route any output onto it (modulation), or to reset it."),
            ("Voices", "Modules marked POLY run once per voice; the rest run once. Poly signals going into a mono module are summed, and mono signals going into a poly one reach every voice. Set the voice count in the top bar, or Mono for one voice with last-note priority (and Legato for glides without a new attack). Each switchable module's menu (…) turns poly on or off."),
            ("Patch matrix", "The same patch as a grid: outputs down the side, inputs across the top. Below it, modulation onto knobs as a list. Handy on a tablet or for big patches."),
            ("Clock", "Sequencers, synced LFOs and delays follow your DAW's tempo and position. When the host is stopped they keep running at its tempo, or switch the clock to Internal and set the tempo here (the app always runs this way)."),
            ("Outside gear", "MIDI out (hardware synth) sends notes and CCs; in your DAW route the plugin's MIDI out to your synth. CV/gate out sends eight DC signals on the plugin's CV outputs for Eurorack through a DC-coupled interface; calibrate with the tuner. To Ouroboros loop sends audio on the loop output so an Ouroboros track can record it."),
            ("Shared with your other apps", "Ouroboros FX is the looper's own 18 effects. BeatPad drums plays BeatPad's kits, including kits you saved in BeatPad. The Akai controllers' mappings follow their factory settings, which Ouroboros Controllers can restore."),
            ("Playing without a keyboard", "Click the keys at the bottom, or use the computer keyboard: A W S E D F T G Y H U J K play an octave, Z and X change octave."),
        ] {
            ui.label(RichText::new(h).strong().color(ACCENT));
            ui.label(t);
            ui.add_space(4.0);
        }
        ui.separator();
        crate::tutor::help_button(ui, &mut st.tutor, crate::STANDALONE.load(Ordering::Relaxed), ACCENT);
        ui.add_space(4.0);
        crate::support::panel(ui, &mut st.support_tex, "Ouroboros Synth", ACCENT, 96.0, ("Guide and source on GitHub", crate::URL));
    });
}

// ------------------------------------------------------------------ keyboard

const KEYMAP: [(egui::Key, i32); 13] = [
    (egui::Key::A, 0),
    (egui::Key::W, 1),
    (egui::Key::S, 2),
    (egui::Key::E, 3),
    (egui::Key::D, 4),
    (egui::Key::F, 5),
    (egui::Key::T, 6),
    (egui::Key::G, 7),
    (egui::Key::Y, 8),
    (egui::Key::H, 9),
    (egui::Key::U, 10),
    (egui::Key::J, 11),
    (egui::Key::K, 12),
];

fn computer_keyboard(ctx: &egui::Context, st: &mut UiState) {
    if ctx.wants_keyboard_input() {
        return;
    }
    let base = (st.octave + 1) * 12;
    let (presses, releases, oct) = ctx.input(|i| {
        let mut p = vec![];
        let mut r = vec![];
        for (k, n) in KEYMAP {
            if i.key_pressed(k) {
                p.push(n);
            }
            if i.key_released(k) {
                r.push(n);
            }
        }
        let o = if i.key_pressed(egui::Key::Z) { -1 } else if i.key_pressed(egui::Key::X) { 1 } else { 0 };
        (p, r, o)
    });
    st.octave = (st.octave + oct).clamp(0, 8);
    for n in presses {
        let note = (base + n).clamp(0, 127) as u8;
        if !st.keys_down.contains(&note) {
            st.keys_down.push(note);
            st.shared.note(note, 0.8);
        }
    }
    for n in releases {
        let note = (base + n).clamp(0, 127) as u8;
        st.keys_down.retain(|&x| x != note);
        st.shared.note(note, 0.0);
    }
}

fn keyboard(ui: &mut Ui, st: &mut UiState) {
    let held: Vec<u8> = st.shared.held.lock().clone();
    ui.horizontal(|ui| {
        if ui.small_button("◀").clicked() {
            st.octave = (st.octave - 1).max(0);
        }
        ui.label(format!("C{}", st.octave - 1));
        if ui.small_button("▶").clicked() {
            st.octave = (st.octave + 1).min(8);
        }
        let first = ((st.octave - 1).max(0) + 1) * 12;
        let whites = 22;
        let size = Vec2::new(ui.available_width().min(whites as f32 * 26.0), 52.0);
        let (r, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let p = ui.painter();
        let ww = r.width() / whites as f32;
        let white_steps = [0, 2, 4, 5, 7, 9, 11];
        let mut rects: Vec<(u8, Rect, bool)> = vec![];
        for w in 0..whites {
            let note = first + (w / 7) * 12 + white_steps[(w % 7) as usize];
            rects.push((note.clamp(0, 127) as u8, Rect::from_min_size(r.min + Vec2::new(w as f32 * ww, 0.0), Vec2::new(ww - 1.0, r.height())), false));
        }
        for w in 0..whites {
            let s = white_steps[(w % 7) as usize];
            if s == 4 || s == 11 {
                continue;
            }
            let note = first + (w / 7) * 12 + s + 1;
            rects.push((note.clamp(0, 127) as u8, Rect::from_min_size(r.min + Vec2::new(w as f32 * ww + ww * 0.65, 0.0), Vec2::new(ww * 0.7, r.height() * 0.6)), true));
        }
        for (n, rr, black) in &rects {
            let on = held.contains(n) || st.mouse_note == Some(*n);
            let col = match (black, on) {
                (_, true) => ACCENT,
                (true, false) => Color32::from_gray(25),
                (false, false) => Color32::from_gray(215),
            };
            p.rect_filled(*rr, 2.0, col);
        }
        // mouse playing: black keys sit on top
        let hit = resp.interact_pointer_pos().and_then(|pos| rects.iter().rev().find(|(_, rr, _)| rr.contains(pos)).map(|(n, _, _)| *n));
        let down = resp.is_pointer_button_down_on();
        match (down, hit, st.mouse_note) {
            (true, Some(n), Some(m)) if n != m => {
                st.shared.note(m, 0.0);
                st.shared.note(n, 0.8);
                st.mouse_note = Some(n);
            }
            (true, Some(n), None) => {
                st.shared.note(n, 0.8);
                st.mouse_note = Some(n);
            }
            (false, _, Some(m)) => {
                st.shared.note(m, 0.0);
                st.mouse_note = None;
            }
            _ => {}
        }
    });
}
