//! The controller layouts on a phone, as the companion sees them.
//!
//! The format is `protocol/LAYOUT_FORMAT.md` and the phone owns it: the phone
//! decides what a layout may contain, and checks everything sent to it again.
//! This side has to be able to draw one, change it, and hand it back intact,
//! including fields a newer phone has that this companion has never heard of.
//! Those are carried in `extra` rather than dropped.
//!
//! Numbers are clamped to the documented ranges on the way in, for the same
//! reason the phone does it: a file can come from anyone.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

pub const FORMAT: &str = "phonepad.layout";
pub const FORMAT_VERSION: u64 = 1;
const MAX_CONTROLS: usize = 64;
const MAX_NAME: usize = 48;
const MAX_LABEL: usize = 8;
/// A phone has a handful of layouts. This only bounds a hostile document.
const MAX_LAYOUTS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ControlType {
    Button,
    Dpad,
    Stick,
    Trigger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Shape {
    #[default]
    Circle,
    RoundedRect,
    Pill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Mapping {
    #[serde(skip_serializing_if = "is_zero")]
    pub buttons: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stick: Option<Side>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trigger: Option<Side>,
}

fn is_zero(v: &u16) -> bool {
    *v == 0
}

/// One control. Defaults match `ControlSpec` in the app's `layout.dart`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Control {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: ControlType,
    #[serde(default)]
    pub mapping: Mapping,
    #[serde(default = "half")]
    pub x: f64,
    #[serde(default = "half")]
    pub y: f64,
    #[serde(default = "default_size")]
    pub size: f64,
    #[serde(default = "one")]
    pub aspect: f64,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default = "default_opacity")]
    pub opacity: f64,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub shape: Shape,
    #[serde(default = "default_deadzone")]
    pub deadzone: f64,
    #[serde(default = "default_anti_deadzone")]
    pub anti_deadzone: f64,
    #[serde(default = "default_saturation")]
    pub saturation: f64,
    #[serde(default = "one")]
    pub sensitivity: f64,
    #[serde(default = "yes")]
    pub circular_range: bool,
    #[serde(default = "yes")]
    pub floating: bool,
    #[serde(default = "yes")]
    pub drift: bool,
    #[serde(default)]
    pub analog_slide: bool,
    #[serde(default = "one")]
    pub response_curve: f64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn half() -> f64 {
    0.5
}
fn one() -> f64 {
    1.0
}
fn yes() -> bool {
    true
}
fn default_size() -> f64 {
    0.115
}
fn default_opacity() -> f64 {
    0.85
}
fn default_deadzone() -> f64 {
    0.02
}
fn default_anti_deadzone() -> f64 {
    0.15
}
fn default_saturation() -> f64 {
    0.92
}

impl Control {
    /// Pull every number into its documented range.
    fn sanitise(&mut self) {
        let clamp = |v: &mut f64, lo: f64, hi: f64, fallback: f64| {
            *v = if v.is_finite() {
                v.clamp(lo, hi)
            } else {
                fallback
            };
        };
        clamp(&mut self.x, 0.0, 1.0, 0.5);
        clamp(&mut self.y, 0.0, 1.0, 0.5);
        clamp(&mut self.size, 0.04, 0.6, 0.115);
        clamp(&mut self.aspect, 0.4, 3.5, 1.0);
        clamp(&mut self.rotation, -0.8, 0.8, 0.0);
        clamp(&mut self.opacity, 0.05, 1.0, 0.85);
        clamp(&mut self.deadzone, 0.0, 0.6, 0.02);
        clamp(&mut self.anti_deadzone, 0.0, 0.5, 0.15);
        clamp(&mut self.saturation, 0.3, 1.0, 0.92);
        clamp(&mut self.sensitivity, 0.3, 2.5, 1.0);
        clamp(&mut self.response_curve, 0.5, 2.5, 1.0);
        // The reserved bit would make the PC reject every packet it is in.
        self.mapping.buttons &= !pp_protocol::buttons::RESERVED;
        self.label = clean(&self.label, MAX_LABEL);
        self.id = clean(&self.id, 32);
    }
}

fn clean(s: &str, max: usize) -> String {
    let printable: String = s.chars().filter(|c| !c.is_control()).collect();
    printable.trim().chars().take(max).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MotionMode {
    #[default]
    Off,
    Steer,
    Aim,
    /// Tilt steers, until `aim_when` says the phone aims instead.
    SteerAim,
}

impl MotionMode {
    pub fn steers(self) -> bool {
        matches!(self, Self::Steer | Self::SteerAim)
    }

    pub fn aims(self) -> bool {
        matches!(self, Self::Aim | Self::SteerAim)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AimWhen {
    #[default]
    Always,
    LeftTrigger,
    LeftBumper,
    RightStick,
}

/// Tilt steering and gyro aim. See `phone/lib/model/motion.dart`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Motion {
    pub mode: MotionMode,
    /// Degrees of tilt for full lock.
    pub steer_range: f64,
    pub aim_when: AimWhen,
    pub aim_sensitivity: f64,
    pub invert_y: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            mode: MotionMode::Off,
            steer_range: 45.0,
            aim_when: AimWhen::Always,
            aim_sensitivity: 1.0,
            invert_y: false,
            extra: Map::new(),
        }
    }
}

impl Motion {
    /// Change mode as a person choosing it means it: with both on, aiming waits
    /// for the bumper, or the view would swing on every corner. As in the app.
    pub fn choose(&mut self, mode: MotionMode) {
        if mode == MotionMode::SteerAim && self.aim_when == AimWhen::Always {
            self.aim_when = AimWhen::LeftBumper;
        }
        self.mode = mode;
    }

    fn sanitise(&mut self) {
        self.steer_range = if self.steer_range.is_finite() {
            self.steer_range.clamp(15.0, 80.0)
        } else {
            45.0
        };
        self.aim_sensitivity = if self.aim_sensitivity.is_finite() {
            self.aim_sensitivity.clamp(0.2, 4.0)
        } else {
            1.0
        };
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// Shipped with the app and not changed since.
    #[serde(default)]
    pub built_in: bool,
    #[serde(default)]
    pub motion: Motion,
    #[serde(default)]
    pub landscape: Vec<Control>,
    #[serde(default)]
    pub portrait: Vec<Control>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Layout {
    fn sanitise(&mut self) {
        self.name = clean(&self.name, MAX_NAME);
        if self.name.is_empty() {
            self.name = "Layout".into();
        }
        self.motion.sanitise();
        for list in [&mut self.landscape, &mut self.portrait] {
            list.truncate(MAX_CONTROLS);
            list.iter_mut().for_each(Control::sanitise);
            list.retain(|c| !c.id.is_empty());
        }
    }

    pub fn controls(&self, landscape: bool) -> &[Control] {
        if landscape {
            &self.landscape
        } else {
            &self.portrait
        }
    }

    pub fn controls_mut(&mut self, landscape: bool) -> &mut Vec<Control> {
        if landscape {
            &mut self.landscape
        } else {
            &mut self.portrait
        }
    }

    /// A `.phonepad` file, readable by the app and by any 1.x companion.
    pub fn to_file(&self) -> String {
        let mut v = serde_json::to_value(self).unwrap_or_default();
        if let Some(o) = v.as_object_mut() {
            o.remove("builtIn");
            o.insert("format".into(), FORMAT.into());
            o.insert("formatVersion".into(), FORMAT_VERSION.into());
        }
        serde_json::to_string_pretty(&v).unwrap_or_default()
    }

    /// Read a `.phonepad` file. Errors are written for the person who dropped
    /// the file on the window.
    pub fn from_file(text: &str) -> Result<Self, String> {
        const NOT_ONE: &str = "This file is not a PhonePad layout.";
        // Notepad and friends put a BOM in front, which JSON does not allow.
        let v: Value =
            serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| NOT_ONE)?;
        if v["format"] != FORMAT {
            return Err(NOT_ONE.into());
        }
        if v["formatVersion"].as_u64().unwrap_or(0) > FORMAT_VERSION {
            return Err(
                "This layout was made with a newer version of PhonePad. Update the \
                        companion and try again."
                    .into(),
            );
        }
        let mut layout = read_layout(v).ok_or(NOT_ONE)?;
        layout.built_in = false;
        layout.extra.remove("format");
        layout.extra.remove("formatVersion");
        if layout.landscape.is_empty() && layout.portrait.is_empty() {
            return Err("This layout has no controls in it.".into());
        }
        if layout.landscape.is_empty() {
            layout.landscape = layout.portrait.clone();
        }
        if layout.portrait.is_empty() {
            layout.portrait = layout.landscape.clone();
        }
        Ok(layout)
    }
}

/// Read one layout, leaving out controls that make no sense rather than
/// refusing the whole thing, as the phone does.
fn read_layout(mut v: Value) -> Option<Layout> {
    let o = v.as_object_mut()?;
    for key in ["landscape", "portrait"] {
        let kept: Vec<Value> = match o.get_mut(key).map(Value::take) {
            Some(Value::Array(list)) => list
                .into_iter()
                .take(MAX_CONTROLS)
                .filter(|c| serde_json::from_value::<Control>(c.clone()).is_ok())
                .collect(),
            _ => Vec::new(),
        };
        o.insert(key.into(), Value::Array(kept));
    }
    if o.get("motion")
        .is_some_and(|m| serde_json::from_value::<Motion>(m.clone()).is_err())
    {
        o.remove("motion");
    }
    let mut layout: Layout = serde_json::from_value(v).ok()?;
    layout.sanitise();
    Some(layout)
}

/// Every layout on one phone.
#[derive(Debug, Clone, PartialEq)]
pub struct Library {
    pub layouts: Vec<Layout>,
    pub active: String,
    /// The controller's area on the phone, in its own units. Only the
    /// proportions matter here.
    pub width: f64,
    pub height: f64,
    /// Counts up each time the phone describes itself again.
    pub revision: u64,
    /// Counts up each time any phone does, on this side. The phone's own count
    /// starts again when the app does, so it cannot say "this is new".
    pub stamp: u64,
}

impl Library {
    pub fn parse(document: &[u8]) -> Result<Self, String> {
        let mut v: Value = serde_json::from_slice(document).map_err(|e| e.to_string())?;
        if v["op"] != "library" {
            return Err("not a layout library".into());
        }
        let layouts: Vec<Layout> = match v["layouts"].take() {
            Value::Array(list) => list
                .into_iter()
                .take(MAX_LAYOUTS)
                .filter_map(read_layout)
                .collect(),
            _ => Vec::new(),
        };
        if layouts.is_empty() {
            return Err("it has no layouts".into());
        }
        let size = |key: &str, fallback: f64| {
            v[key]
                .as_f64()
                .filter(|n| (100.0..10_000.0).contains(n))
                .unwrap_or(fallback)
        };
        Ok(Self {
            layouts,
            active: v["active"].as_str().unwrap_or_default().to_string(),
            width: size("width", 915.0),
            height: size("height", 412.0),
            revision: v["revision"].as_u64().unwrap_or(0),
            stamp: 0,
        })
    }

    pub fn is_landscape(&self) -> bool {
        self.width >= self.height
    }

    /// The phone's proportions held the given way.
    pub fn aspect(&self, landscape: bool) -> f64 {
        let long = self.width.max(self.height);
        let short = self.width.min(self.height);
        if landscape {
            long / short
        } else {
            short / long
        }
    }

    pub fn active_layout(&self) -> &Layout {
        self.layouts
            .iter()
            .find(|l| l.id == self.active)
            .unwrap_or(&self.layouts[0])
    }
}

// --- what the PC can ask of the phone ----------------------------------------

fn document(v: Value) -> Vec<u8> {
    v.to_string().into_bytes()
}

/// Use this layout. The phone switches to it and remembers.
pub fn activate(id: &str) -> Vec<u8> {
    document(json!({ "op": "activate", "id": id }))
}

/// Show this on the controller now, and keep nothing.
pub fn preview(layout: &Layout) -> Vec<u8> {
    document(json!({ "op": "preview", "layout": layout }))
}

/// Drop whatever was being previewed.
pub fn revert() -> Vec<u8> {
    document(json!({ "op": "revert" }))
}

pub fn save(layout: &Layout) -> Vec<u8> {
    document(json!({ "op": "save", "layout": layout }))
}

/// Add as a new layout, under a new id the phone picks. Used for "Save as
/// copy" and for a file someone shared.
pub fn add(layout: &Layout) -> Vec<u8> {
    document(json!({ "op": "add", "layout": layout }))
}

pub fn rename(id: &str, name: &str) -> Vec<u8> {
    document(json!({ "op": "rename", "id": id, "name": clean(name, MAX_NAME) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Value {
        json!({
            "id": "one", "name": "One", "builtIn": true,
            "landscape": [
                { "id": "a", "type": "button", "mapping": { "buttons": 4096 },
                  "x": 0.6, "y": 0.8, "size": 0.115, "label": "A", "shape": "circle",
                  "glow": 3 },
                { "id": "l", "type": "stick", "mapping": { "stick": "left" }, "x": 0.2, "y": 0.7 }
            ],
            "portrait": [ { "id": "a", "type": "button", "x": 0.5, "y": 0.5 } ],
            "future": { "kept": true }
        })
    }

    fn library(layouts: Value) -> Vec<u8> {
        document(json!({
            "op": "library", "active": "one", "width": 915, "height": 412,
            "revision": 3, "layouts": layouts
        }))
    }

    #[test]
    fn a_library_parses_with_the_apps_own_defaults() {
        let lib = Library::parse(&library(json!([sample()]))).unwrap();
        assert_eq!(lib.revision, 3);
        assert!(lib.is_landscape());
        assert!((lib.aspect(false) - 412.0 / 915.0).abs() < 1e-9);
        let l = lib.active_layout();
        assert_eq!(l.name, "One");
        assert_eq!(l.landscape[1].anti_deadzone, 0.15);
        assert_eq!(l.landscape[1].mapping.stick, Some(Side::Left));
        assert_eq!(l.motion.mode, MotionMode::Off);
    }

    #[test]
    fn fields_from_a_newer_phone_survive_an_edit_here() {
        let lib = Library::parse(&library(json!([sample()]))).unwrap();
        let mut l = lib.layouts[0].clone();
        l.landscape[0].x = 0.25;
        let sent: Value = serde_json::from_slice(&save(&l)).unwrap();
        assert_eq!(sent["layout"]["future"]["kept"], true);
        assert_eq!(sent["layout"]["landscape"][0]["glow"], 3);
        assert_eq!(sent["layout"]["landscape"][0]["x"], 0.25);
    }

    #[test]
    fn steering_and_aiming_together_is_read_and_chosen_as_the_app_does() {
        let mut v = sample();
        v["motion"] = json!({ "mode": "steerAim", "aimWhen": "leftBumper" });
        let mut m = read_layout(v).unwrap().motion;
        assert!(m.mode.steers() && m.mode.aims());
        assert_eq!(m.aim_when, AimWhen::LeftBumper);

        m = Motion::default();
        m.choose(MotionMode::SteerAim);
        assert_eq!(m.aim_when, AimWhen::LeftBumper);
        m.aim_when = AimWhen::RightStick;
        m.choose(MotionMode::SteerAim);
        assert_eq!(m.aim_when, AimWhen::RightStick, "a choice already made");
    }

    #[test]
    fn a_file_round_trips() {
        let l = read_layout(sample()).unwrap();
        let mut back = Layout::from_file(&l.to_file()).unwrap();
        assert!(!back.built_in);
        back.built_in = true;
        assert_eq!(back, l);
        assert!(Layout::from_file(&format!("\u{feff}{}", l.to_file())).is_ok());
    }

    #[test]
    fn hostile_files_are_clamped_or_refused() {
        for junk in ["", "[]", "{}", "null", r#"{"format":"other"}"#] {
            assert!(Layout::from_file(junk).is_err(), "{junk}");
        }
        let newer = json!({ "format": FORMAT, "formatVersion": 2 }).to_string();
        assert!(Layout::from_file(&newer).unwrap_err().contains("newer"));

        let wild = json!({
            "format": FORMAT, "formatVersion": 1, "name": "x".repeat(500),
            "motion": { "mode": "steer", "steerRange": 1e9 },
            "landscape": [
                { "id": "a", "type": "button", "x": -50, "y": 1e300, "size": 90,
                  "label": "a\u{0}very long label", "mapping": { "buttons": 0xFFFF } },
                { "id": "bad", "type": "rocket" },
                { "type": "button" },
                7
            ]
        });
        let l = Layout::from_file(&wild.to_string()).unwrap();
        assert_eq!(l.landscape.len(), 1);
        let c = &l.landscape[0];
        assert_eq!((c.x, c.y, c.size), (0.0, 1.0, 0.6));
        assert_eq!(c.label, "avery lo");
        assert_eq!(c.mapping.buttons, 0xF7FF);
        assert_eq!(l.name.len(), MAX_NAME);
        assert_eq!(l.motion.steer_range, 80.0);
        assert_eq!(
            l.portrait, l.landscape,
            "a missing orientation is filled in"
        );
    }

    #[test]
    fn nonsense_documents_are_refused_not_panicked_on() {
        for d in [&b""[..], b"{", b"[]", b"{\"op\":\"library\"}", b"\xff\xfe"] {
            assert!(Library::parse(d).is_err());
        }
        assert!(Library::parse(&library(json!([1, "x", null]))).is_err());
    }
}
