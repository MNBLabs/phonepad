//! The Test tab: the phone's controller, lit up by what it is sending, and a
//! list that ticks itself off as each control is used.
//!
//! Answers "does everything work?" without a game: the picture shows what
//! arrives from the phone, and the line under it shows what Windows then tells
//! games. Between them they place a problem on one side or the other.

use std::time::{Duration, Instant};

use eframe::egui::{self, vec2, Rect, RichText, Sense};
use pp_core::layout::{AimWhen, Control, ControlType, Layout, MotionMode, Side};
use pp_core::server::{Command, Seen};
use pp_core::{Core, PlayerLive};
use pp_protocol::buttons;

use crate::brand::{self, GOOD, INK, INK2 as DIM, WARN};
use crate::{elevate, pad, xinput};

/// Reads the pad through Windows, as any game would.
const GAME: &str = "https://phonepad.dynshift.com/play/";

/// How far an axis has to go to count as "all the way". Sticks are drawn to
/// 32767, and a thumb that got this far would get the rest.
const FULL: i16 = 29_000;
/// Tilting this far each way proves the sensor steers.
const TILTED: i16 = 12_000;
/// Reading back through Windows lags the phone by a packet or two while
/// something is moving. Only a lasting difference means anything.
const PATIENCE: Duration = Duration::from_millis(700);

const BUTTONS: [(&str, u16); 15] = [
    ("A", buttons::A),
    ("B", buttons::B),
    ("X", buttons::X),
    ("Y", buttons::Y),
    ("LB", buttons::LB),
    ("RB", buttons::RB),
    ("L3", buttons::LS),
    ("R3", buttons::RS),
    ("View", buttons::BACK),
    ("Menu", buttons::START),
    ("Xbox", buttons::GUIDE),
    ("D-pad up", buttons::DPAD_UP),
    ("D-pad down", buttons::DPAD_DOWN),
    ("D-pad left", buttons::DPAD_LEFT),
    ("D-pad right", buttons::DPAD_RIGHT),
];

#[derive(Default)]
pub struct TestRun {
    buzzed: bool,
    felt: Option<bool>,
    last_agreed: Option<Instant>,
}

/// What this layout can send, so nobody is asked to press what is not there.
struct Has {
    buttons: u16,
    sticks: [bool; 2],
    triggers: [bool; 2],
}

fn has(controls: &[Control]) -> Has {
    let mut h = Has {
        buttons: 0,
        sticks: [false; 2],
        triggers: [false; 2],
    };
    for c in controls.iter().filter(|c| c.visible) {
        match c.kind {
            ControlType::Button => h.buttons |= c.mapping.buttons,
            ControlType::Dpad => h.buttons |= 0x000F,
            ControlType::Stick => h.sticks[(c.mapping.stick == Some(Side::Right)) as usize] = true,
            ControlType::Trigger => {
                h.triggers[(c.mapping.trigger == Some(Side::Right)) as usize] = true
            }
        }
    }
    h
}

fn stick_done(seen: &Seen, first_axis: usize) -> bool {
    (first_axis..first_axis + 2).all(|a| seen.min[a] <= -FULL && seen.max[a] >= FULL)
}

/// Whether motion has driven a stick both ways: 0 for steering, 1 for aiming.
fn moved(seen: &Seen, stick: usize) -> bool {
    let (low, high) = seen.motion[stick];
    low <= -TILTED && high >= TILTED
}

impl TestRun {
    pub fn show(&mut self, ui: &mut egui::Ui, core: &Core, player: usize) -> Option<crate::Tab> {
        let live = core.shared.player(player);
        let library = core
            .shared
            .libraries
            .lock()
            .ok()
            .and_then(|l| l[player].clone());
        let landscape = library.as_ref().is_none_or(|l| l.is_landscape());
        let aspect = library
            .as_ref()
            .map_or(915.0 / 412.0, |l| l.aspect(landscape)) as f32;
        let layout: Layout = library
            .as_ref()
            .map_or_else(crate::standard_layout, |l| l.active_layout().clone());
        let mut go = None;

        if !live.connected {
            ui.label(
                RichText::new("Connect a phone to test it")
                    .family(brand::display())
                    .size(16.0),
            );
            ui.label(
                RichText::new(
                    "Open PhonePad on the phone and tap this PC. Everything you press shows up \
                     here as it arrives.",
                )
                .color(DIM),
            );
        } else {
            let left = remaining(&live, &layout, landscape, self.felt == Some(true));
            ui.label(
                RichText::new(if left == 0 {
                    "Everything works".to_string()
                } else {
                    format!("Use every control once: {left} to go")
                })
                .family(brand::display())
                .size(16.0)
                .color(if left == 0 { GOOD } else { INK }),
            );
            ui.label(
                RichText::new("In any order. A game that is running will react to it too.")
                    .color(DIM),
            );
        }
        if live.connected {
            ui.add_space(6.0);
            let done = remaining(&live, &layout, landscape, self.felt == Some(true)) == 0;
            // The obvious next thing once everything works, and there before
            // that for anyone who would rather find out by playing.
            let play = if done {
                brand::primary(ui, "Play One Bar Left")
            } else {
                ui.button("Play One Bar Left")
            };
            if play
                .on_hover_text(
                    "A free game in your browser that uses all of this: steering, aiming, \
                     buttons and rumble. Choose the Arcade layout for it.",
                )
                .clicked()
            {
                elevate::open_https(GAME);
            }
        }
        ui.add_space(10.0);

        let width = ui.available_width();
        let height = if landscape {
            (width / aspect).min(330.0)
        } else {
            380.0
        };
        let (room, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let screen = pad::phone(ui.painter(), room, aspect);
        pad::draw(
            ui.painter(),
            screen,
            layout.controls(landscape),
            &pad::View {
                state: live.connected.then_some(&live.state),
                ..Default::default()
            },
        );
        ui.add_space(10.0);
        if !live.connected {
            return None;
        }
        self.windows_line(ui, &live);
        ui.add_space(16.0);

        let has = has(layout.controls(landscape));
        let seen = &live.seen;
        brand::section(ui, "Buttons", |ui| {
            ui.horizontal_wrapped(|ui| {
                for (name, bit) in BUTTONS {
                    if has.buttons & bit != 0 {
                        tick(ui, name, seen.buttons & bit != 0);
                    }
                }
            });
            let missing: Vec<&str> = BUTTONS
                .iter()
                .filter(|(_, b)| has.buttons & b == 0)
                .map(|(n, _)| *n)
                .collect();
            if !missing.is_empty() {
                ui.label(
                    RichText::new(format!("Not on this layout: {}.", missing.join(", ")))
                        .color(DIM)
                        .small(),
                );
            }
        });
        ui.add_space(14.0);

        brand::section(ui, "Sticks and triggers", |ui| {
            egui::Grid::new("analogue")
                .num_columns(4)
                .spacing([14.0, 8.0])
                .show(ui, |ui| {
                    let s = &live.state;
                    for (i, name, x, y) in [
                        (0, "Left stick", s.lx, s.ly),
                        (1, "Right stick", s.rx, s.ry),
                    ] {
                        if !has.sticks[i] && !(live.motion || layout.motion.mode != MotionMode::Off)
                        {
                            continue;
                        }
                        reach(ui, seen, i * 2, x, y);
                        tick(ui, name, stick_done(seen, i * 2));
                        ui.label(RichText::new("Push it all the way round").color(DIM));
                        ui.label(
                            RichText::new(format!("{x:>6}, {y:>6}"))
                                .monospace()
                                .color(DIM),
                        );
                        ui.end_row();
                    }
                    for (i, name, now, most) in [(0, "LT", s.lt, seen.lt), (1, "RT", s.rt, seen.rt)]
                    {
                        if !has.triggers[i] {
                            continue;
                        }
                        bar(ui, now, most);
                        tick(ui, name, most >= 250);
                        ui.label(RichText::new("Pull it fully").color(DIM));
                        ui.label(
                            RichText::new(format!("{now:>3} of 255"))
                                .monospace()
                                .color(DIM),
                        );
                        ui.end_row();
                    }
                });
        });
        ui.add_space(14.0);

        brand::section(ui, "Motion", |ui| {
            let mode = layout.motion.mode;
            if mode == MotionMode::Off {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("Off in \"{}\".", layout.name)).color(DIM));
                    if ui.button("Turn it on in Layouts").clicked() {
                        go = Some(crate::Tab::Layouts);
                    }
                });
                return;
            }
            let hold = match layout.motion.aim_when {
                AimWhen::Always => "Turn the phone left, then right",
                AimWhen::LeftBumper => "Hold LB and turn the phone left, then right",
                AimWhen::LeftTrigger => "Hold LT and turn the phone left, then right",
                AimWhen::RightStick => "Touch the right stick and turn the phone left, then right",
            };
            for (on, name, stick, how) in [
                (
                    mode.steers(),
                    "Tilt steering",
                    0,
                    "Tilt the phone left, then right",
                ),
                (mode.aims(), "Gyro aim", 1, hold),
            ] {
                if on {
                    ui.horizontal_wrapped(|ui| {
                        tick(ui, name, moved(seen, stick));
                        ui.label(RichText::new(how).color(DIM));
                    });
                }
            }
            if !live.motion {
                ui.label(
                    RichText::new("Nothing from the sensor. Is it switched off on the controller?")
                        .color(WARN),
                );
            }
        });
        ui.add_space(14.0);

        brand::section(ui, "Rumble", |ui| {
            ui.horizontal_wrapped(|ui| {
                tick(ui, "Rumble", self.felt == Some(true));
                if ui.button("Buzz the phone").clicked() {
                    core.send(Command::TestRumble(player));
                    self.buzzed = true;
                    self.felt = None;
                }
                if self.buzzed && self.felt.is_none() {
                    ui.label(RichText::new("Did it buzz?").color(DIM));
                    if ui.button("Yes").clicked() {
                        self.felt = Some(true);
                    }
                    if ui.button("No").clicked() {
                        self.felt = Some(false);
                    }
                }
                if self.felt == Some(false) {
                    ui.label(
                        RichText::new(
                            "Check Vibrate on press in the app's settings, and that the phone's \
                             own vibration is on.",
                        )
                        .color(WARN),
                    );
                }
            });
        });
        ui.add_space(16.0);
        if ui.button("Start again").clicked() {
            core.shared.clear_seen(player);
            *self = Self::default();
        }
        ui.add_space(12.0);
        go
    }

    /// The far end: what a game would be told right now.
    fn windows_line(&mut self, ui: &mut egui::Ui, live: &PlayerLive) {
        let now = Instant::now();
        let (text, colour) = match live.user_index {
            None => (
                "Windows has not given this controller a slot. Games cannot see it yet.".into(),
                WARN,
            ),
            Some(slot) => {
                let agreed = xinput::read(slot).is_some_and(|w| xinput::agrees(&live.state, &w));
                if agreed || self.last_agreed.is_none() {
                    self.last_agreed = Some(now);
                }
                let recent = self
                    .last_agreed
                    .is_some_and(|t| now.duration_since(t) < PATIENCE);
                if recent {
                    (
                        format!(
                            "Windows reports the same to games, as controller {}.",
                            slot + 1
                        ),
                        GOOD,
                    )
                } else {
                    (
                        "Windows is not reporting this to games. Try Re-attach controller on Home."
                            .into(),
                        WARN,
                    )
                }
            }
        };
        ui.label(RichText::new(text).color(colour));
    }
}

fn remaining(live: &PlayerLive, layout: &Layout, landscape: bool, felt: bool) -> usize {
    let has = has(layout.controls(landscape));
    let seen = &live.seen;
    let mut left = (has.buttons & !seen.buttons).count_ones() as usize;
    for i in 0..2 {
        left += (has.sticks[i] && !stick_done(seen, i * 2)) as usize;
        left += (has.triggers[i] && [seen.lt, seen.rt][i] < 250) as usize;
    }
    let mode = layout.motion.mode;
    left += (mode.steers() && !moved(seen, 0)) as usize;
    left += (mode.aims() && !moved(seen, 1)) as usize;
    left + !felt as usize
}

/// A name with a box that fills once it has been used. The fill and the tick
/// both say it, so neither has to be seen in colour.
fn tick(ui: &mut egui::Ui, name: &str, done: bool) {
    let font = egui::FontId::new(13.5, brand::semibold());
    let galley = ui
        .painter()
        .layout_no_wrap(name.to_owned(), font, if done { GOOD } else { INK });
    let (rect, r) = ui.allocate_exact_size(vec2(galley.size().x + 26.0, 24.0), Sense::hover());
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, done, name));
    let p = ui.painter();
    let b = Rect::from_center_size(rect.left_center() + vec2(8.0, 0.0), vec2(14.0, 14.0));
    if done {
        p.rect_filled(b, 4, GOOD);
        let at = |x: f32, y: f32| b.min + vec2(x, y);
        p.line(
            vec![at(3.5, 7.5), at(6.0, 10.0), at(10.5, 4.5)],
            egui::Stroke::new(1.8_f32, egui::Color32::WHITE),
        );
    } else {
        p.rect_stroke(
            b,
            4,
            egui::Stroke::new(1.5_f32, brand::INK3),
            egui::StrokeKind::Inside,
        );
    }
    p.galley(
        rect.left_center() + vec2(22.0, -galley.size().y / 2.0),
        galley,
        INK,
    );
}

/// How far a stick has been in each direction, and where it is now.
fn reach(ui: &mut egui::Ui, seen: &Seen, first_axis: usize, x: i16, y: i16) {
    let (rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
    let p = ui.painter();
    let scale = |v: i16| v as f32 / 32767.0 * 19.0;
    let c = rect.center();
    p.rect_filled(rect, 6, brand::SUNKEN);
    let been = Rect::from_min_max(
        c + vec2(
            scale(seen.min[first_axis]),
            -scale(seen.max[first_axis + 1]),
        ),
        c + vec2(
            scale(seen.max[first_axis]),
            -scale(seen.min[first_axis + 1]),
        ),
    );
    p.rect_filled(been, 4, brand::BRAND.gamma_multiply(0.30));
    p.circle_filled(c + vec2(scale(x), -scale(y)), 4.0, brand::ACCENT);
}

fn bar(ui: &mut egui::Ui, now: u8, most: u8) {
    let (rect, _) = ui.allocate_exact_size(vec2(40.0, 12.0), Sense::hover());
    let p = ui.painter();
    let part = |v: u8| {
        Rect::from_min_size(
            rect.min,
            vec2(rect.width() * v as f32 / 255.0, rect.height()),
        )
    };
    p.rect_filled(rect, 4, brand::SUNKEN);
    p.rect_filled(part(most), 4, brand::BRAND.gamma_multiply(0.30));
    p.rect_filled(part(now), 4, brand::ACCENT);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn everything() -> Seen {
        Seen {
            buttons: 0xF7FF,
            min: [-32767; 4],
            max: [32767; 4],
            lt: 255,
            rt: 255,
            motion: [(-20000, 20000); 2],
        }
    }

    #[test]
    fn the_run_ends_when_everything_on_the_layout_has_been_used() {
        let mut l = crate::standard_layout();
        let mut live = PlayerLive::default();
        // 15 buttons and directions, two sticks, two triggers, and rumble.
        assert_eq!(remaining(&live, &l, true, false), 20);
        live.seen = everything();
        assert_eq!(remaining(&live, &l, true, false), 1);
        assert_eq!(remaining(&live, &l, true, true), 0);

        // Tilt is asked for only when the layout uses it.
        l.motion.mode = MotionMode::Steer;
        live.seen.motion[0] = (0, 20000);
        assert_eq!(remaining(&live, &l, true, true), 1, "one way is not both");

        // Steering has been proved here and aiming has not, and each is asked
        // for by itself.
        l.motion.mode = MotionMode::SteerAim;
        live.seen.motion = [(-20000, 20000), (0, 0)];
        assert_eq!(remaining(&live, &l, true, true), 1);
        live.seen.motion[0] = (0, 0);
        assert_eq!(remaining(&live, &l, true, true), 2);
    }

    #[test]
    fn a_control_that_is_hidden_is_not_asked_for() {
        let mut l = crate::standard_layout();
        for c in &mut l.landscape {
            c.visible = c.kind != ControlType::Dpad;
        }
        assert_eq!(has(&l.landscape).buttons & 0x000F, 0);
        assert_eq!(remaining(&PlayerLive::default(), &l, true, true), 15);
    }

    #[test]
    fn half_a_stick_is_not_a_stick() {
        let mut s = everything();
        s.min[2] = -5000;
        assert!(stick_done(&s, 0));
        assert!(!stick_done(&s, 2));
    }
}
