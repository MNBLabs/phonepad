//! The Layouts tab: every layout on the phone, and an editor for the one in use.
//!
//! The phone owns its layouts. What is edited here is a draft; each change is
//! shown on the phone as it is made and kept only by Save. The list and the
//! draft are only ever replaced by what the phone says it has.

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use eframe::egui::{self, pos2, vec2, Color32, Key, Pos2, Rect, RichText, Sense, Stroke};
use pp_core::layout::{
    self, AimWhen, Control, ControlType, Layout, Library, Mapping, MotionMode, Shape, Side,
};
use pp_core::server::Command;
use pp_core::Core;
use pp_protocol::buttons;

use crate::brand::{self, BAD, GOOD, INK, INK2 as DIM, WARN};
use crate::{files, pad};

/// How often a drag is sent to the phone. Fast enough to feel attached,
/// slow enough that each one arrives before the next is ready.
const PREVIEW_EVERY: Duration = Duration::from_millis(50);
/// How long the phone has to confirm a save before we say it did not.
const ANSWER_WITHIN: Duration = Duration::from_secs(4);
const UNDO_STEPS: usize = 60;

enum Drag {
    /// Grabbed this far from the control's centre, so it does not jump.
    Move(egui::Vec2),
    Resize,
}

enum Note {
    Good(String),
    Bad(String),
}

#[derive(Default)]
pub struct Editor {
    /// Which library the draft came from, and whose.
    player: usize,
    stamp: u64,
    library: Option<Library>,

    draft: Option<Layout>,
    dirty: bool,
    undo: Vec<Layout>,
    selected: Option<String>,
    landscape: bool,
    snap: bool,
    drag: Option<Drag>,
    /// A slider being dragged or a name being typed has had its undo step.
    stepped: bool,

    preview_due: bool,
    last_preview: Option<Instant>,

    /// Something the phone was asked to keep, and what to say once it answers
    /// with a library that has it. Nothing is called saved before then.
    asked: Option<(String, Instant)>,

    /// A layout picked while there are unsaved changes; asked about first.
    wants: Option<String>,
    dialog: Option<Receiver<files::Outcome>>,
    note: Option<(Note, Instant)>,
}

impl Editor {
    pub fn new() -> Self {
        Self {
            landscape: true,
            snap: true,
            ..Default::default()
        }
    }

    fn say(&mut self, note: Note) {
        self.note = Some((note, Instant::now()));
    }

    fn ask(&mut self, done: String) {
        self.note = None;
        self.asked = Some((done, Instant::now()));
    }

    /// The phone never answered, so whatever is in the draft is not kept
    /// anywhere yet. Give it back as unsaved work.
    fn give_up_waiting(&mut self) {
        if self
            .asked
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() > ANSWER_WITHIN)
        {
            self.asked = None;
            self.dirty = true;
            self.say(Note::Bad(
                "The phone did not confirm that. Check it is still connected, then save again."
                    .into(),
            ));
        }
    }

    fn send(&self, core: &Core, document: Vec<u8>, preview: bool) {
        core.send(Command::SendLayout {
            player: self.player,
            document,
            preview,
        });
    }

    /// Take up whatever the phone last said, without losing work in progress.
    fn follow(&mut self, now: Option<&Library>, player: usize) {
        if player != self.player {
            *self = Self {
                player,
                landscape: self.landscape,
                snap: self.snap,
                ..Default::default()
            };
        }
        let Some(lib) = now.filter(|l| l.stamp != self.stamp) else {
            return;
        };
        let first = self.library.is_none();
        self.stamp = lib.stamp;
        if let Some((done, _)) = self.asked.take() {
            self.say(Note::Good(done));
        }
        let turned = self
            .library
            .as_ref()
            .is_none_or(|old| old.is_landscape() != lib.is_landscape());
        // Turning the phone turns the picture; choosing a side by hand lasts
        // until the phone is next turned.
        if turned {
            self.landscape = lib.is_landscape();
        }
        let still_there = self
            .draft
            .as_ref()
            .is_some_and(|d| lib.layouts.iter().any(|l| l.id == d.id));
        if self.dirty && still_there {
            // The phone may have reconnected and forgotten the preview.
            self.preview_due = true;
        } else {
            if self.dirty && !first {
                self.note = Some((
                    Note::Bad("That layout is no longer on the phone.".into()),
                    Instant::now(),
                ));
            }
            self.dirty = false;
            self.undo.clear();
            let active = lib.active_layout().clone();
            if self.draft.as_ref().is_none_or(|d| d.id != active.id) {
                self.selected = None;
            }
            self.draft = Some(active);
        }
        self.library = Some(lib.clone());
    }

    // --- changing the draft ---------------------------------------------------

    fn snapshot(&mut self) {
        if let Some(d) = &self.draft {
            if self.undo.last() != Some(d) {
                self.undo.push(d.clone());
            }
            if self.undo.len() > UNDO_STEPS {
                self.undo.remove(0);
            }
        }
    }

    fn changed(&mut self) {
        self.dirty = true;
        self.preview_due = true;
    }

    fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.draft = Some(previous);
            self.changed();
        }
    }

    fn control_mut(&mut self) -> Option<&mut Control> {
        let id = self.selected.clone()?;
        let landscape = self.landscape;
        self.draft
            .as_mut()?
            .controls_mut(landscape)
            .iter_mut()
            .find(|c| c.id == id)
    }

    fn add(&mut self, kind: ControlType) {
        let id = self.fresh_id(kind);
        let mut c: Control = serde_json::from_value(serde_json::json!({
            "id": id, "type": kind, "x": 0.5, "y": 0.5,
        }))
        .expect("a control needs only an id and a type");
        // The same starting points the phone's own editor uses.
        match kind {
            ControlType::Button => {
                c.mapping.buttons = buttons::A;
                c.label = "A".into();
            }
            ControlType::Trigger => {
                c.mapping.trigger = Some(Side::Left);
                c.label = "LT".into();
                c.size = 0.185;
                c.aspect = 0.66;
                c.shape = Shape::RoundedRect;
                c.analog_slide = true;
            }
            ControlType::Stick => {
                c.mapping.stick = Some(Side::Left);
                c.size = 0.32;
                c.response_curve = 1.3;
            }
            ControlType::Dpad => {
                c.size = 0.235;
                c.deadzone = 0.28;
            }
        }
        self.insert(c);
    }

    fn insert(&mut self, c: Control) {
        self.snapshot();
        let landscape = self.landscape;
        let id = c.id.clone();
        if let Some(d) = &mut self.draft {
            d.controls_mut(landscape).push(c);
        }
        self.selected = Some(id);
        self.changed();
    }

    fn fresh_id(&self, kind: ControlType) -> String {
        let stem = match kind {
            ControlType::Button => "button",
            ControlType::Dpad => "dpad",
            ControlType::Stick => "stick",
            ControlType::Trigger => "trigger",
        };
        let taken = |id: &str| {
            self.draft
                .iter()
                .flat_map(|d| d.landscape.iter().chain(&d.portrait))
                .any(|c| c.id == id)
        };
        (1..)
            .map(|n| format!("{stem}-pc{n}"))
            .find(|id| !taken(id))
            .expect("there is always another number")
    }

    fn duplicate(&mut self) {
        let Some(mut c) = self.control_mut().map(|c| c.clone()) else {
            return;
        };
        c.id = self.fresh_id(c.kind);
        c.x = (c.x + 0.06).min(0.98);
        c.y = (c.y + 0.06).min(0.98);
        self.insert(c);
    }

    fn delete(&mut self) {
        let Some(id) = self.selected.take() else {
            return;
        };
        self.snapshot();
        let landscape = self.landscape;
        if let Some(d) = &mut self.draft {
            d.controls_mut(landscape).retain(|c| c.id != id);
        }
        self.changed();
    }

    // --- the phone ------------------------------------------------------------

    fn save(&mut self, core: &Core) {
        let Some(d) = self.draft.clone() else { return };
        self.send(core, layout::save(&d), false);
        self.dirty = false;
        self.preview_due = false;
        self.undo.clear();
        self.ask(format!("\"{}\" saved on the phone.", d.name));
    }

    fn revert(&mut self, core: &Core) {
        self.send(core, layout::revert(), false);
        self.dirty = false;
        self.preview_due = false;
        self.undo.clear();
        let id = self.draft.as_ref().map(|d| d.id.clone());
        self.draft = self.library.as_ref().and_then(|l| {
            l.layouts
                .iter()
                .find(|x| Some(&x.id) == id.as_ref())
                .cloned()
        });
    }

    fn switch(&mut self, core: &Core, id: &str) {
        self.send(core, layout::activate(id), false);
        // Show it at once; the phone's answer follows and settles it.
        if let Some(lib) = &mut self.library {
            lib.active = id.to_string();
            self.draft = Some(lib.active_layout().clone());
        }
        self.selected = None;
        self.dirty = false;
        self.undo.clear();
    }

    fn import(&mut self, core: &Core, l: Layout, editable: bool) {
        if !editable {
            self.say(Note::Bad(
                "Open the controller on the phone first, then add the file.".into(),
            ));
            return;
        }
        self.dirty = false;
        self.send(core, layout::add(&l), false);
        self.ask(format!("\"{}\" added to the phone.", l.name));
    }

    fn pump(&mut self, core: &Core, editable: bool) {
        if !self.preview_due || !editable {
            return;
        }
        if self
            .last_preview
            .is_some_and(|t| t.elapsed() < PREVIEW_EVERY)
        {
            return;
        }
        if let Some(d) = &self.draft {
            self.send(core, layout::preview(d), true);
        }
        self.preview_due = false;
        self.last_preview = Some(Instant::now());
    }

    // --- the tab ---------------------------------------------------------------

    pub fn show(&mut self, ctx: &egui::Context, core: &Core, player: usize) {
        if let Ok(all) = core.shared.libraries.lock() {
            self.follow(all[player].as_ref(), player);
        }
        self.give_up_waiting();
        let connected = core.shared.player(player).connected;
        let editable = connected && self.library.is_some();

        if let Some(rx) = &self.dialog {
            match rx.try_recv() {
                Ok(outcome) => {
                    self.dialog = None;
                    match outcome {
                        files::Outcome::Opened(l) => self.import(core, l, editable),
                        files::Outcome::Saved(p) => self.say(Note::Good(format!(
                            "Saved to {}.",
                            p.file_name().unwrap_or_default().to_string_lossy()
                        ))),
                        files::Outcome::Cancelled => {}
                        files::Outcome::Failed(e) => self.say(Note::Bad(e)),
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(_) => self.dialog = None,
            }
        }
        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            if let Some(path) = f.path {
                match files::read(&path) {
                    Ok(l) => self.import(core, l, editable),
                    Err(e) => self.say(Note::Bad(e)),
                }
            }
        }

        if self.library.is_none() {
            self.nothing_yet(ctx, connected);
            return;
        }
        if editable {
            self.keys(ctx);
        }

        let side = egui::Frame::new()
            .fill(brand::PAPER)
            .inner_margin(egui::Margin::symmetric(20, 12));
        egui::SidePanel::left("layouts")
            .exact_width(212.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(side)
            .show(ctx, |ui| self.list(ui, core, editable));
        egui::SidePanel::right("inspector")
            .exact_width(272.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(side)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_enabled_ui(editable, |ui| self.inspector(ui, core));
                });
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(brand::PAPER)
                    .inner_margin(egui::Margin::symmetric(4, 12)),
            )
            .show(ctx, |ui| self.canvas(ui, core, editable, connected));
        self.pump(core, editable);
    }

    fn nothing_yet(&self, ctx: &egui::Context, connected: bool) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(brand::PAPER)
                    .inner_margin(egui::Margin::symmetric(20, 12)),
            )
            .show(ctx, |ui| {
                let (title, body) = if connected {
                    (
                        "Waiting for the phone's layouts",
                        "They arrive a moment after it connects. If nothing appears, update \
                         PhonePad on the phone to 1.2: older versions cannot share them.",
                    )
                } else {
                    (
                        "Your phone's layouts appear here",
                        "Open PhonePad on the phone and tap this PC. Its controller shows up \
                         here, with every layout on it, and you can move things around while \
                         you hold it.",
                    )
                };
                ui.label(RichText::new(title).family(brand::display()).size(16.0));
                ui.add_space(4.0);
                ui.label(RichText::new(body).color(DIM));
                ui.add_space(16.0);
                let room = ui.available_rect_before_wrap();
                let room = Rect::from_min_size(
                    room.min,
                    vec2(room.width().min(720.0), room.height().min(360.0)),
                );
                let screen = pad::phone(ui.painter(), room, 915.0 / 412.0);
                let example = crate::standard_layout();
                pad::draw(
                    ui.painter(),
                    screen,
                    &example.landscape,
                    &pad::View::default(),
                );
            });
    }

    /// Every layout, each with its own small picture.
    fn list(&mut self, ui: &mut egui::Ui, core: &Core, editable: bool) {
        let Some(lib) = self.library.clone() else {
            return;
        };
        ui.label(
            RichText::new("On the phone")
                .family(brand::display())
                .size(16.0),
        );
        ui.add_space(6.0);

        let mut picked = None;
        let bottom = 44.0;
        egui::ScrollArea::vertical()
            .max_height(ui.available_height() - bottom)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for l in &lib.layouts {
                    let active = l.id == lib.active;
                    let shown = match &self.draft {
                        Some(d) if d.id == l.id => d,
                        _ => l,
                    };
                    if card(ui, shown, active, self.dirty && active, lib.aspect(true)).clicked()
                        && editable
                        && !active
                    {
                        picked = Some(l.id.clone());
                    }
                    ui.add_space(8.0);
                }
            });
        if let Some(id) = picked {
            if self.dirty {
                self.wants = Some(id);
            } else {
                self.switch(core, &id);
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            if ui
                .add_enabled(
                    editable && self.dialog.is_none(),
                    egui::Button::new("Add from file…"),
                )
                .on_hover_text(
                    "Adds a .phonepad file somebody shared. You can also drop one on this window.",
                )
                .clicked()
            {
                self.dialog = Some(files::open());
            }
        });
    }

    fn canvas(&mut self, ui: &mut egui::Ui, core: &Core, editable: bool, connected: bool) {
        ui.horizontal_wrapped(|ui| {
            for (text, on) in [("Landscape", true), ("Portrait", false)] {
                if brand::tab(ui, text, self.landscape == on).clicked() {
                    self.landscape = on;
                    self.selected = None;
                }
            }
            ui.add_enabled_ui(editable, |ui| {
                ui.checkbox(&mut self.snap, "Snap");
                ui.menu_button("Add", |ui| {
                    for (text, kind) in [
                        ("Button", ControlType::Button),
                        ("Stick", ControlType::Stick),
                        ("D-pad", ControlType::Dpad),
                        ("Trigger", ControlType::Trigger),
                    ] {
                        if ui.button(text).clicked() {
                            self.add(kind);
                            ui.close();
                        }
                    }
                });
                if ui
                    .add_enabled(!self.undo.is_empty(), egui::Button::new("Undo"))
                    .on_hover_text("Ctrl+Z")
                    .clicked()
                {
                    self.undo();
                }
            });
        });
        ui.add_space(8.0);

        // Asked in place rather than in a dialog over the thing being asked
        // about.
        if let Some(id) = self.wants.clone() {
            let name = self
                .draft
                .as_ref()
                .map(|d| d.name.clone())
                .unwrap_or_default();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("\"{name}\" has unsaved changes.")).color(WARN));
                if ui.button("Save and switch").clicked() {
                    self.save(core);
                    self.switch(core, &id);
                    self.wants = None;
                }
                if ui.button("Discard").clicked() {
                    self.switch(core, &id);
                    self.wants = None;
                }
                if ui.button("Keep editing").clicked() {
                    self.wants = None;
                }
            });
            ui.add_space(8.0);
        }

        let foot = 66.0;
        let room = ui.available_rect_before_wrap();
        let room = Rect::from_min_max(room.min, pos2(room.right(), room.bottom() - foot));
        let aspect = self
            .library
            .as_ref()
            .map_or(2.2, |l| l.aspect(self.landscape)) as f32;
        let response = ui.allocate_rect(room, Sense::click_and_drag());
        let screen = pad::phone(ui.painter(), room, aspect);
        if self.snap && editable {
            grid(ui.painter(), screen);
        }
        if editable {
            self.handle(&response, screen);
        }
        if let Some(d) = &self.draft {
            pad::draw(
                ui.painter(),
                screen,
                d.controls(self.landscape),
                &pad::View {
                    selected: self.selected.as_deref(),
                    state: None,
                    show_hidden: true,
                },
            );
        }
        if let (true, Some(handle)) = (editable, self.resize_handle(screen)) {
            ui.painter().circle(
                handle,
                5.0,
                brand::BRAND,
                Stroke::new(1.5_f32, Color32::WHITE),
            );
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if self.dirty {
                if ui
                    .add_enabled_ui(editable, |ui| brand::primary(ui, "Save on the phone"))
                    .inner
                    .clicked()
                {
                    self.save(core);
                }
                if ui
                    .add_enabled(editable, egui::Button::new("Revert"))
                    .clicked()
                {
                    self.revert(core);
                }
            }
            let (text, colour) = match &self.note {
                _ if !connected => (
                    "The phone is not connected. These are the layouts it had last; open the \
                     controller on it to edit them."
                        .to_string(),
                    WARN,
                ),
                Some((Note::Bad(t), at)) if at.elapsed() < Duration::from_secs(8) => {
                    (t.clone(), BAD)
                }
                Some((Note::Good(t), at)) if at.elapsed() < Duration::from_secs(4) => {
                    (t.clone(), GOOD)
                }
                _ if self.asked.is_some() => ("Saving on the phone…".into(), DIM),
                _ if self.dirty => (
                    "The phone shows this now, and keeps it when you save.".into(),
                    DIM,
                ),
                _ => (
                    "Click a control to change it, or drag it. The phone follows.".into(),
                    DIM,
                ),
            };
            ui.add(egui::Label::new(RichText::new(text).color(colour)).wrap());
        });
    }

    fn selected_geometry(&self, screen: Rect) -> Option<(pad::Geometry, &Control)> {
        let id = self.selected.as_ref()?;
        let c = self
            .draft
            .as_ref()?
            .controls(self.landscape)
            .iter()
            .find(|c| c.id == *id)?;
        Some((pad::geometry(c, screen), c))
    }

    fn resize_handle(&self, screen: Rect) -> Option<Pos2> {
        self.selected_geometry(screen)
            .map(|(g, c)| g.bounds(c).right_bottom())
    }

    fn handle(&mut self, r: &egui::Response, screen: Rect) {
        let pointer = r.interact_pointer_pos();
        if let (true, Some(p)) = (
            r.is_pointer_button_down_on() && self.drag.is_none(),
            pointer,
        ) {
            let on_handle = self
                .resize_handle(screen)
                .is_some_and(|h| h.distance(p) < 12.0);
            if on_handle {
                self.snapshot();
                self.drag = Some(Drag::Resize);
            } else {
                let hit = self.draft.as_ref().and_then(|d| {
                    d.controls(self.landscape)
                        .iter()
                        .rev()
                        .find(|c| pad::geometry(c, screen).hit(c, p, 1.0))
                        .map(|c| (c.id.clone(), pad::geometry(c, screen).centre))
                });
                match hit {
                    Some((id, centre)) => {
                        self.selected = Some(id);
                        self.snapshot();
                        self.drag = Some(Drag::Move(p - centre));
                    }
                    None => self.selected = None,
                }
            }
        }
        if r.dragged() {
            if let (Some(p), Some(drag)) = (pointer, &self.drag) {
                let snap = self.snap;
                match *drag {
                    Drag::Move(grip) => {
                        let at = p - grip - screen.min;
                        let mut x = (at.x / screen.width()) as f64;
                        let mut y = (at.y / screen.height()) as f64;
                        if snap {
                            // The same grid the phone's editor snaps to.
                            x = (x * 40.0).round() / 40.0;
                            y = (y * 24.0).round() / 24.0;
                        }
                        self.place(x, y);
                    }
                    Drag::Resize => {
                        let unit = screen.size().min_elem();
                        if let Some(c) = self.control_mut() {
                            let g = pad::geometry(c, screen);
                            let half = (p - g.centre).abs();
                            // The corner follows the pointer, whichever of the
                            // two sides it is nearer to giving.
                            let narrow = if c.shape == Shape::Circle || c.kind == ControlType::Stick
                            {
                                half.max_elem()
                            } else {
                                half.y.max(half.x / c.aspect as f32)
                            };
                            let size = (narrow * 2.0 / unit) as f64;
                            let size = if snap {
                                (size * 100.0).round() / 100.0
                            } else {
                                size
                            };
                            let size = size.clamp(0.04, 0.6);
                            if c.size != size {
                                c.size = size;
                                self.changed();
                            }
                        }
                    }
                }
            }
        }
        if !r.is_pointer_button_down_on() && self.drag.take().is_some() {
            // A click that moved nothing is not a step to undo.
            if self.undo.last() == self.draft.as_ref() {
                self.undo.pop();
            }
        }
    }

    fn place(&mut self, x: f64, y: f64) {
        let (x, y) = (x.clamp(0.02, 0.98), y.clamp(0.02, 0.98));
        if let Some(c) = self.control_mut() {
            if (c.x, c.y) != (x, y) {
                (c.x, c.y) = (x, y);
                self.changed();
            }
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let (undo, delete, escape, step) = ctx.input(|i| {
            let fine = if i.modifiers.shift { 0.002 } else { 0.01 };
            let axis = |neg: Key, pos: Key| {
                (i.key_pressed(pos) as i8 - i.key_pressed(neg) as i8) as f64 * fine
            };
            (
                i.modifiers.command && i.key_pressed(Key::Z),
                i.key_pressed(Key::Delete),
                i.key_pressed(Key::Escape),
                (
                    axis(Key::ArrowLeft, Key::ArrowRight),
                    axis(Key::ArrowUp, Key::ArrowDown),
                ),
            )
        });
        if undo {
            self.undo();
        }
        if delete {
            self.delete();
        }
        if escape {
            self.selected = None;
        }
        if step != (0.0, 0.0) {
            if let Some((x, y)) = self.control_mut().map(|c| (c.x, c.y)) {
                self.snapshot();
                self.place(x + step.0, y + step.1);
            }
        }
    }

    // --- settings ---------------------------------------------------------------

    fn inspector(&mut self, ui: &mut egui::Ui, core: &Core) {
        ui.spacing_mut().slider_width = 150.0;
        // A slider's rail is painted in the button fill, which is white, and
        // here it would be white on paper.
        ui.visuals_mut().widgets.inactive.bg_fill = brand::LINE;
        let busy = ui.input(|i| i.pointer.any_down()) || ui.ctx().wants_keyboard_input();
        if !busy {
            self.stepped = false;
        }
        if self.control_mut().is_some() {
            self.control_settings(ui);
        } else {
            self.layout_settings(ui, core);
        }
    }

    /// Run `edit` on a copy and keep it if anything changed, with one undo step
    /// per gesture: a slider being dragged is one change, not sixty.
    fn apply<T: Clone + PartialEq>(
        &mut self,
        ui: &mut egui::Ui,
        get: impl Fn(&mut Self) -> Option<&mut T>,
        edit: impl FnOnce(&mut egui::Ui, &mut T),
    ) {
        let Some(before) = get(self).map(|v| v.clone()) else {
            return;
        };
        let mut after = before.clone();
        edit(ui, &mut after);
        if after == before {
            return;
        }
        if !std::mem::replace(&mut self.stepped, true) {
            self.snapshot();
        }
        if let Some(v) = get(self) {
            *v = after;
        }
        self.changed();
    }

    fn control_settings(&mut self, ui: &mut egui::Ui) {
        let kind = self.control_mut().map(|c| c.kind);
        let title = match kind {
            Some(ControlType::Button) => "Button",
            Some(ControlType::Dpad) => "D-pad",
            Some(ControlType::Stick) => "Stick",
            Some(ControlType::Trigger) => "Trigger",
            None => return,
        };
        ui.label(RichText::new(title).family(brand::display()).size(16.0));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.small_button("Duplicate").clicked() {
                self.duplicate();
            }
            if ui
                .small_button(RichText::new("Delete").color(BAD))
                .clicked()
            {
                self.delete();
            }
            if ui.small_button("Done").clicked() {
                self.selected = None;
            }
        });
        ui.add_space(8.0);
        self.apply(ui, Self::control_mut, control_fields);
    }

    fn layout_settings(&mut self, ui: &mut egui::Ui, core: &Core) {
        let Some(saved_name) = self
            .library
            .as_ref()
            .map(|l| l.active_layout().name.clone())
        else {
            return;
        };
        ui.label(
            RichText::new("This layout")
                .family(brand::display())
                .size(16.0),
        );
        ui.add_space(6.0);
        ui.label(RichText::new("Name").color(DIM));
        self.apply(
            ui,
            |e| e.draft.as_mut().map(|d| &mut d.name),
            |ui, name| {
                ui.add(
                    egui::TextEdit::singleline(name)
                        .char_limit(48)
                        .margin(egui::Margin::symmetric(12, 7))
                        .desired_width(f32::INFINITY),
                );
            },
        );
        ui.add_space(14.0);

        ui.label(RichText::new("Motion").family(brand::display()).size(16.0));
        ui.add_space(6.0);
        self.apply(
            ui,
            |e| e.draft.as_mut().map(|d| &mut d.motion),
            motion_fields,
        );
        ui.add_space(14.0);

        ui.label(
            RichText::new("Keep and share")
                .family(brand::display())
                .size(16.0),
        );
        ui.add_space(6.0);
        let Some(draft) = self.draft.clone() else {
            return;
        };
        if ui
            .button("Save as a copy")
            .on_hover_text("Adds this as a new layout and leaves the original as it was.")
            .clicked()
        {
            let mut copy = draft.clone();
            if copy.name == saved_name {
                copy.name = format!("{} copy", copy.name.chars().take(43).collect::<String>());
            }
            self.dirty = false;
            self.preview_due = false;
            self.undo.clear();
            self.send(core, layout::add(&copy), false);
            self.ask(format!("\"{}\" added to the phone.", copy.name));
        }
        if ui
            .add_enabled(
                self.dialog.is_none(),
                egui::Button::new("Export to a file…"),
            )
            .on_hover_text(
                "A .phonepad file. It describes where the controls are and how they respond, \
                 and nothing else, so it is safe to share and safe to open.",
            )
            .clicked()
        {
            self.dialog = Some(files::save(&draft));
        }
    }
}

fn grid(painter: &egui::Painter, screen: Rect) {
    let line = Stroke::new(1.0_f32, Color32::from_white_alpha(12));
    for i in 1..20 {
        let x = screen.left() + screen.width() * i as f32 / 20.0;
        painter.vline(x, screen.y_range(), line);
    }
    for i in 1..12 {
        let y = screen.top() + screen.height() * i as f32 / 12.0;
        painter.hline(screen.x_range(), y, line);
    }
}

fn card(ui: &mut egui::Ui, l: &Layout, active: bool, unsaved: bool, aspect: f64) -> egui::Response {
    let width = ui.available_width();
    let picture = (width - 16.0) / aspect as f32 + 4.0;
    let (rect, r) = ui.allocate_exact_size(vec2(width, picture + 52.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, active, &l.name));
    if !ui.is_rect_visible(rect) {
        return r;
    }
    let (fill, edge) = if active {
        (brand::RAISED, Stroke::new(2.0_f32, brand::ACCENT))
    } else if r.hovered() {
        (brand::RAISED, Stroke::new(1.0_f32, brand::INK3))
    } else {
        (brand::RAISED, Stroke::new(1.0_f32, brand::LINE))
    };
    let p = ui.painter();
    p.rect(rect, brand::RADIUS_M, fill, edge, egui::StrokeKind::Inside);
    let frame = Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(width - 16.0, picture));
    let screen = pad::phone(p, frame, aspect as f32);
    pad::draw(p, screen, &l.landscape, &pad::View::default());

    let what = if unsaved {
        "Unsaved changes"
    } else if active {
        "In use"
    } else {
        match l.motion.mode {
            MotionMode::Steer => "Tilt steering",
            MotionMode::Aim => "Gyro aim",
            MotionMode::SteerAim => "Steer and aim",
            MotionMode::Off => "",
        }
    };
    let text = p.with_clip_rect(rect.shrink(8.0));
    let y = frame.bottom() + 5.0;
    text.text(
        pos2(rect.left() + 10.0, y),
        egui::Align2::LEFT_TOP,
        &l.name,
        egui::FontId::new(14.0, brand::semibold()),
        INK,
    );
    text.text(
        pos2(rect.left() + 10.0, y + 17.0),
        egui::Align2::LEFT_TOP,
        what,
        egui::FontId::new(11.5, egui::FontFamily::Proportional),
        if unsaved { WARN } else { DIM },
    );
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn slider(ui: &mut egui::Ui, name: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>) {
    ui.label(RichText::new(name).color(DIM).small());
    ui.add(egui::Slider::new(v, range).max_decimals(2));
}

const SENDS: [(&str, u16); 15] = [
    ("A", buttons::A),
    ("B", buttons::B),
    ("X", buttons::X),
    ("Y", buttons::Y),
    ("LB", buttons::LB),
    ("RB", buttons::RB),
    ("L3", buttons::LS),
    ("R3", buttons::RS),
    ("MENU", buttons::START),
    ("VIEW", buttons::BACK),
    ("XBOX", buttons::GUIDE),
    ("D-pad up", buttons::DPAD_UP),
    ("D-pad down", buttons::DPAD_DOWN),
    ("D-pad left", buttons::DPAD_LEFT),
    ("D-pad right", buttons::DPAD_RIGHT),
];

fn control_fields(ui: &mut egui::Ui, c: &mut Control) {
    ui.checkbox(&mut c.visible, "Shown on the controller");
    match c.kind {
        ControlType::Button => {
            ui.label(RichText::new("Sends").color(DIM).small());
            let now = SENDS.iter().find(|(_, b)| *b == c.mapping.buttons);
            egui::ComboBox::from_id_salt("sends")
                .selected_text(now.map_or("Several buttons", |(n, _)| n))
                .show_ui(ui, |ui| {
                    for (name, bit) in SENDS {
                        if ui
                            .selectable_label(c.mapping.buttons == bit, name)
                            .clicked()
                        {
                            // Follow the button with its label, unless the
                            // label is one somebody chose.
                            let ours =
                                c.label.is_empty() || SENDS.iter().any(|(n, _)| *n == c.label);
                            if ours && name.len() <= 4 {
                                c.label = name.into();
                            }
                            c.mapping = Mapping {
                                buttons: bit,
                                ..Default::default()
                            };
                        }
                    }
                });
        }
        ControlType::Stick | ControlType::Trigger => {
            let stick = c.kind == ControlType::Stick;
            ui.horizontal(|ui| {
                for side in [Side::Left, Side::Right] {
                    let text = match (stick, side) {
                        (true, Side::Left) => "Left stick",
                        (true, Side::Right) => "Right stick",
                        (false, Side::Left) => "LT",
                        (false, Side::Right) => "RT",
                    };
                    let now = if stick {
                        c.mapping.stick
                    } else {
                        c.mapping.trigger
                    };
                    if brand::tab(ui, text, now == Some(side)).clicked() {
                        c.mapping = Mapping {
                            stick: stick.then_some(side),
                            trigger: (!stick).then_some(side),
                            ..Default::default()
                        };
                        if !stick {
                            c.label = text.into();
                        }
                    }
                }
            });
        }
        ControlType::Dpad => {}
    }
    if c.kind != ControlType::Dpad {
        ui.label(RichText::new("Label").color(DIM).small());
        ui.add(
            egui::TextEdit::singleline(&mut c.label)
                .char_limit(8)
                .margin(egui::Margin::symmetric(12, 7))
                .desired_width(110.0),
        );
    }
    if matches!(c.kind, ControlType::Button | ControlType::Trigger) {
        ui.horizontal(|ui| {
            for (text, shape) in [
                ("Circle", Shape::Circle),
                ("Rounded", Shape::RoundedRect),
                ("Pill", Shape::Pill),
            ] {
                if brand::tab(ui, text, c.shape == shape).clicked() {
                    c.shape = shape;
                }
            }
        });
    }
    slider(ui, "Size", &mut c.size, 0.04..=0.6);
    if c.shape != Shape::Circle {
        slider(ui, "Width", &mut c.aspect, 0.4..=3.5);
    }
    slider(ui, "Opacity", &mut c.opacity, 0.05..=1.0);
    slider(ui, "Rotation", &mut c.rotation, -0.8..=0.8);

    match c.kind {
        ControlType::Stick => {
            ui.add_space(8.0);
            slider(ui, "Sensitivity", &mut c.sensitivity, 0.3..=2.5);
            slider(ui, "Response curve", &mut c.response_curve, 0.5..=2.5);
            slider(ui, "Deadzone", &mut c.deadzone, 0.0..=0.5);
            slider(
                ui,
                "Skip the game's deadzone",
                &mut c.anti_deadzone,
                0.0..=0.5,
            );
            ui.checkbox(&mut c.floating, "Centre where the thumb lands");
            ui.checkbox(&mut c.circular_range, "Circular range");
        }
        ControlType::Dpad => slider(ui, "Deadzone", &mut c.deadzone, 0.05..=0.6),
        ControlType::Trigger => {
            ui.checkbox(&mut c.analog_slide, "Slide for a partial pull");
            if c.analog_slide {
                slider(ui, "Response curve", &mut c.response_curve, 0.5..=2.5);
            }
        }
        ControlType::Button => {}
    }
}

fn motion_fields(ui: &mut egui::Ui, m: &mut layout::Motion) {
    // Four choices to a row, in a column made for three.
    ui.spacing_mut().button_padding.x = 9.0;
    ui.spacing_mut().item_spacing.x = 2.0;
    ui.horizontal(|ui| {
        for (text, mode) in [
            ("Off", MotionMode::Off),
            ("Steer", MotionMode::Steer),
            ("Aim", MotionMode::Aim),
            ("Both", MotionMode::SteerAim),
        ] {
            if brand::tab(ui, text, m.mode == mode).clicked() {
                m.choose(mode);
            }
        }
    });
    let about = match m.mode {
        MotionMode::Off => "Steer by tilting the phone like a wheel, or aim by turning it.",
        MotionMode::Steer => "Tilting the phone like a steering wheel moves the left stick.",
        MotionMode::Aim => "Turning the phone moves the right stick, on top of the thumb.",
        MotionMode::SteerAim => {
            "Tilting steers. While the button below is held, turning the phone aims instead."
        }
    };
    ui.label(RichText::new(about).color(DIM).small());
    if m.mode.steers() {
        ui.label(RichText::new("Full lock at").color(DIM).small());
        ui.add(
            egui::Slider::new(&mut m.steer_range, 15.0..=80.0)
                .step_by(1.0)
                .suffix("°"),
        );
    }
    if m.mode.aims() {
        ui.label(RichText::new("Aim while holding").color(DIM).small());
        ui.horizontal(|ui| {
            for (text, when) in [
                ("None", AimWhen::Always),
                ("LB", AimWhen::LeftBumper),
                ("LT", AimWhen::LeftTrigger),
                ("Stick", AimWhen::RightStick),
            ] {
                if brand::tab(ui, text, m.aim_when == when).clicked() {
                    m.aim_when = when;
                }
            }
        });
        slider(ui, "Sensitivity", &mut m.aim_sensitivity, 0.2..=4.0);
        ui.checkbox(&mut m.invert_y, "Invert up and down");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(stamp: u64, ids: &[&str], active: &str) -> Library {
        let layouts = ids
            .iter()
            .map(|id| Layout {
                id: id.to_string(),
                name: id.to_string(),
                ..crate::standard_layout()
            })
            .collect();
        Library {
            layouts,
            active: active.into(),
            width: 915.0,
            height: 412.0,
            revision: stamp,
            stamp,
        }
    }

    fn editing() -> Editor {
        let mut e = Editor::new();
        e.follow(Some(&library(1, &["one", "two"], "one")), 0);
        e.selected = Some("a".into());
        e.snapshot();
        e.place(0.25, 0.25);
        assert!(e.dirty && e.preview_due);
        e
    }

    #[test]
    fn work_in_progress_survives_the_phone_describing_itself_again() {
        let mut e = editing();
        e.preview_due = false;
        // It reconnected, or was turned: same layouts, new description.
        e.follow(Some(&library(2, &["one", "two"], "one")), 0);
        assert!(e.dirty);
        assert_eq!(e.control_mut().unwrap().x, 0.25);
        assert!(e.preview_due, "the phone has to be shown the draft again");
    }

    #[test]
    fn a_layout_deleted_on_the_phone_ends_its_draft_and_says_so() {
        let mut e = editing();
        e.follow(Some(&library(2, &["two"], "two")), 0);
        assert!(!e.dirty);
        assert_eq!(e.draft.as_ref().unwrap().id, "two");
        assert!(matches!(e.note, Some((Note::Bad(_), _))));
    }

    #[test]
    fn nothing_is_called_saved_until_the_phone_says_so() {
        let mut e = editing();
        e.dirty = false;
        e.ask("saved".into());
        assert!(e.note.is_none());
        e.follow(Some(&library(2, &["one"], "one")), 0);
        assert!(matches!(&e.note, Some((Note::Good(t), _)) if t == "saved"));

        // And when it never answers, the work is still here to save again.
        let mut e = editing();
        e.dirty = false;
        e.asked = Some(("saved".into(), Instant::now() - ANSWER_WITHIN * 2));
        e.give_up_waiting();
        assert!(e.dirty);
        assert_eq!(e.control_mut().unwrap().x, 0.25);
    }

    #[test]
    fn undo_goes_back_one_change_at_a_time() {
        let mut e = editing();
        let start = crate::standard_layout();
        let x = |e: &mut Editor| e.control_mut().unwrap().x;
        e.snapshot();
        e.place(0.5, 0.5);
        e.undo();
        assert_eq!(x(&mut e), 0.25);
        e.undo();
        let was = start.landscape.iter().find(|c| c.id == "a").unwrap().x;
        assert_eq!(x(&mut e), was);
        e.undo(); // nothing left, and nothing breaks
    }

    #[test]
    fn a_duplicate_gets_an_id_of_its_own() {
        let mut e = editing();
        e.duplicate();
        e.duplicate();
        let mut ids: Vec<_> = e
            .draft
            .unwrap()
            .landscape
            .into_iter()
            .map(|c| c.id)
            .collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n);
    }

    #[test]
    fn another_players_phone_does_not_inherit_a_draft() {
        let mut e = editing();
        e.follow(Some(&library(5, &["one"], "one")), 1);
        assert!(!e.dirty);
        assert_ne!(e.draft.unwrap().landscape[0].x, 0.25);
    }

    #[test]
    fn a_control_cannot_be_dragged_off_the_screen() {
        let mut e = editing();
        e.place(-4.0, 9.0);
        let c = e.control_mut().unwrap();
        assert_eq!((c.x, c.y), (0.02, 0.98));
    }
}
