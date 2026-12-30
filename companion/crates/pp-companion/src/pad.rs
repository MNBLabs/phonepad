//! Draws the phone's controller, the way the phone draws it.
//!
//! A port of `phone/lib/ui/controller_painter.dart`, in the same units and with
//! the same alphas, because the point of the picture is that it is *this*
//! phone's controller and not an illustration of one. When one changes, both
//! change.

use eframe::egui::{
    self, epaint::PathShape, epaint::TextShape, pos2, vec2, Color32, FontId, Painter, Pos2, Rect,
    Stroke, Vec2,
};
use pp_core::layout::{Control, ControlType, Shape, Side};
use pp_protocol::{buttons, ControllerState};

use crate::brand;

/// Where one control is on screen.
#[derive(Clone, Copy)]
pub struct Geometry {
    pub centre: Pos2,
    pub size: Vec2,
}

impl Geometry {
    pub fn radius(&self) -> f32 {
        self.size.min_elem() / 2.0
    }

    /// Same rule as `ControlGeometry.hitTest` in the app.
    pub fn hit(&self, c: &Control, p: Pos2, slop: f32) -> bool {
        let d = p - self.centre;
        if c.shape == Shape::Circle {
            d.length() <= self.radius() * slop
        } else {
            d.x.abs() <= self.size.x / 2.0 * slop && d.y.abs() <= self.size.y / 2.0 * slop
        }
    }

    pub fn bounds(&self, c: &Control) -> Rect {
        let size = if c.shape == Shape::Circle || c.kind == ControlType::Stick {
            Vec2::splat(self.radius() * 2.0)
        } else {
            self.size
        };
        Rect::from_center_size(self.centre, size)
    }
}

/// Positions are fractions of the screen; sizes are fractions of its shorter
/// edge.
pub fn geometry(c: &Control, area: Rect) -> Geometry {
    let unit = area.size().min_elem();
    Geometry {
        centre: area.min + vec2(c.x as f32 * area.width(), c.y as f32 * area.height()),
        size: vec2(c.size as f32 * unit * c.aspect as f32, c.size as f32 * unit),
    }
}

#[derive(Default)]
pub struct View<'a> {
    pub selected: Option<&'a str>,
    /// What the phone is sending, lit up on the controls that send it.
    pub state: Option<&'a ControllerState>,
    /// Draw hidden controls faintly instead of not at all, so they can be
    /// found again in the editor.
    pub show_hidden: bool,
}

const IDLE: f32 = 20.0;
const PRESSED: f32 = 61.0;
const OUTLINE: f32 = 89.0;
const OUTLINE_ACTIVE: f32 = 240.0;
const LABEL: f32 = 204.0;
const STICK_BASE: f32 = 15.0;
const STICK_KNOB: f32 = 138.0;

fn white(alpha: f32, factor: f32) -> Color32 {
    Color32::from_white_alpha((alpha * factor).clamp(0.0, 255.0) as u8)
}

/// A pen for one control: its rotation, its opacity, and how thick a line is at
/// this scale.
struct Pen<'a> {
    painter: &'a Painter,
    centre: Pos2,
    sin: f32,
    cos: f32,
    alpha: f32,
    /// Screen points per point on the phone, so a thumbnail has thin lines.
    scale: f32,
}

impl Pen<'_> {
    fn at(&self, p: Pos2) -> Pos2 {
        let d = p - self.centre;
        self.centre
            + vec2(
                d.x * self.cos - d.y * self.sin,
                d.x * self.sin + d.y * self.cos,
            )
    }

    fn stroke(&self, width: f32, colour: Color32) -> Stroke {
        // A line thinner than a pixel is drawn as one, fainter. Asked for the
        // real width, the renderer leaves bright specks along curves.
        const THINNEST: f32 = 1.15;
        let width = width * self.scale;
        if width >= THINNEST {
            Stroke::new(width, colour)
        } else {
            Stroke::new(
                THINNEST,
                colour.gamma_multiply((width / THINNEST).max(0.55)),
            )
        }
    }

    fn edge(&self, down: bool, selected: bool, factor: f32) -> Stroke {
        if selected {
            self.stroke(3.0, brand::BRAND)
        } else if down {
            self.stroke(2.5, white(OUTLINE_ACTIVE, self.alpha * factor))
        } else {
            self.stroke(2.0, white(OUTLINE, self.alpha * factor))
        }
    }

    fn polygon(&self, points: &[Pos2], fill: Color32, stroke: Stroke) {
        let points = points.iter().map(|p| self.at(*p)).collect();
        self.painter
            .add(PathShape::convex_polygon(points, fill, stroke));
    }

    fn circle(&self, at: Pos2, r: f32, fill: Color32, stroke: Stroke) {
        self.painter.circle(self.at(at), r, fill, stroke);
    }

    fn text(&self, text: &str, at: Pos2, size: f32, factor: f32) {
        if text.is_empty() || size < 4.0 {
            return;
        }
        let colour = white(LABEL, self.alpha * factor);
        let galley = self.painter.layout_no_wrap(
            text.to_owned(),
            FontId::new(size, brand::semibold()),
            colour,
        );
        let half = galley.size() / 2.0;
        // Text turns about its top-left corner, so place that corner.
        let corner = self.at(at)
            - vec2(
                half.x * self.cos - half.y * self.sin,
                half.x * self.sin + half.y * self.cos,
            );
        self.painter
            .add(TextShape::new(corner, galley, colour).with_angle(self.sin.atan2(self.cos)));
    }
}

/// A rectangle's outline with each corner rounded by its own radius, clockwise
/// from the top left.
fn rounded(r: Rect, radii: [f32; 4]) -> Vec<Pos2> {
    let mut out = Vec::with_capacity(28);
    let quarter = std::f32::consts::FRAC_PI_2;
    let corners = [
        (r.left_top(), vec2(1.0, 1.0)),
        (r.right_top(), vec2(-1.0, 1.0)),
        (r.right_bottom(), vec2(-1.0, -1.0)),
        (r.left_bottom(), vec2(1.0, -1.0)),
    ];
    for (i, (corner, inward)) in corners.into_iter().enumerate() {
        let rad = radii[i].min(r.width() / 2.0).min(r.height() / 2.0);
        if rad <= 0.1 {
            out.push(corner);
            continue;
        }
        let centre = corner + inward * rad;
        let start = std::f32::consts::PI + quarter * i as f32;
        for k in 0..=6 {
            let a = start + quarter * k as f32 / 6.0;
            out.push(centre + vec2(a.cos(), a.sin()) * rad);
        }
    }
    // Where two corners meet, as they do on a pill, they share a point. Drawn
    // twice it leaves a stray pixel in the anti-aliased edge.
    out.dedup_by(|a, b| a.distance(*b) < 0.05);
    if out.len() > 1 && out[0].distance(out[out.len() - 1]) < 0.05 {
        out.pop();
    }
    out
}

/// The part of a convex outline below `y`.
fn below(points: &[Pos2], y: f32) -> Vec<Pos2> {
    let mut out = Vec::with_capacity(points.len() + 2);
    for (i, &b) in points.iter().enumerate() {
        let a = points[(i + points.len() - 1) % points.len()];
        if (a.y < y) != (b.y < y) {
            let t = (y - a.y) / (b.y - a.y);
            out.push(pos2(a.x + (b.x - a.x) * t, y));
        }
        if b.y >= y {
            out.push(b);
        }
    }
    out
}

pub fn draw(painter: &Painter, area: Rect, controls: &[Control], view: &View<'_>) {
    let painter = painter.with_clip_rect(area.intersect(painter.clip_rect()));
    // The phone's short edge is about 400 points; lines are drawn for that.
    let scale = area.size().min_elem() / 400.0;
    for c in controls {
        if !c.visible && !view.show_hidden {
            continue;
        }
        let g = geometry(c, area);
        let (sin, cos) = (c.rotation as f32).sin_cos();
        let pen = Pen {
            painter: &painter,
            centre: g.centre,
            sin,
            cos,
            alpha: if c.visible {
                (c.opacity as f32).clamp(0.05, 1.0)
            } else {
                0.18
            },
            scale,
        };
        let selected = view.selected == Some(c.id.as_str());
        match c.kind {
            ControlType::Button => {
                let down = view.state.is_some_and(|s| {
                    c.mapping.buttons != 0 && s.buttons & c.mapping.buttons == c.mapping.buttons
                });
                shape(
                    &pen,
                    c,
                    &g,
                    white(if down { PRESSED } else { IDLE }, pen.alpha),
                    pen.edge(down, selected, 1.0),
                );
                label(&pen, c, &g, down);
            }
            ControlType::Trigger => trigger(&pen, c, &g, view.state, selected),
            ControlType::Dpad => dpad(&pen, &g, view.state, selected),
            ControlType::Stick => stick(&pen, c, &g, view.state, selected),
        }
    }
}

fn corner_radius(c: &Control, g: &Geometry) -> f32 {
    match c.shape {
        Shape::Pill => g.size.y / 2.0,
        _ => g.size.min_elem() * 0.34,
    }
}

fn shape(pen: &Pen<'_>, c: &Control, g: &Geometry, fill: Color32, stroke: Stroke) {
    if c.shape == Shape::Circle {
        pen.circle(g.centre, g.radius(), fill, stroke);
    } else {
        let r = Rect::from_center_size(g.centre, g.size);
        pen.polygon(&rounded(r, [corner_radius(c, g); 4]), fill, stroke);
    }
}

fn label(pen: &Pen<'_>, c: &Control, g: &Geometry, down: bool) {
    let share = if c.label.chars().count() > 2 {
        0.30
    } else {
        0.46
    };
    pen.text(
        &c.label,
        g.centre,
        g.size.min_elem() * share,
        if down { 1.0 } else { 0.85 },
    );
}

fn trigger(
    pen: &Pen<'_>,
    c: &Control,
    g: &Geometry,
    state: Option<&ControllerState>,
    selected: bool,
) {
    let value = match (state, c.mapping.trigger) {
        (Some(s), Some(Side::Left)) => s.lt,
        (Some(s), Some(Side::Right)) => s.rt,
        _ => 0,
    };
    let travel = value as f32 / 255.0;
    shape(pen, c, g, white(IDLE, pen.alpha), Stroke::NONE);
    if travel > 0.0 {
        // Filled from the bottom by the value being sent, inside the shape.
        let r = Rect::from_center_size(g.centre, g.size);
        let outline = if c.shape == Shape::Circle {
            rounded(
                Rect::from_center_size(g.centre, Vec2::splat(g.radius() * 2.0)),
                [g.radius(); 4],
            )
        } else {
            rounded(r, [corner_radius(c, g); 4])
        };
        let filled = below(&outline, r.bottom() - r.height() * travel);
        if filled.len() > 2 {
            pen.polygon(&filled, white(PRESSED, pen.alpha), Stroke::NONE);
        }
    }
    shape(
        pen,
        c,
        g,
        Color32::TRANSPARENT,
        pen.edge(value > 0, selected, 1.0),
    );
    label(pen, c, g, value > 0);
}

fn stick(
    pen: &Pen<'_>,
    c: &Control,
    g: &Geometry,
    state: Option<&ControllerState>,
    selected: bool,
) {
    let r = g.radius();
    let (x, y) = match (state, c.mapping.stick) {
        (Some(s), Some(Side::Left)) => (s.lx, s.ly),
        (Some(s), Some(Side::Right)) => (s.rx, s.ry),
        _ => (0, 0),
    };
    let held = x != 0 || y != 0;
    pen.circle(
        g.centre,
        r,
        white(STICK_BASE, pen.alpha),
        pen.edge(held, selected, 0.9),
    );
    // Where Windows was told the stick is, up being positive.
    let knob = g.centre + vec2(x as f32, -(y as f32)) / 32767.0 * r;
    pen.circle(knob, r * 0.40, white(STICK_KNOB, pen.alpha), Stroke::NONE);
    pen.circle(
        knob,
        r * 0.40 * 0.62,
        Color32::TRANSPARENT,
        pen.stroke(1.2, Color32::from_black_alpha((38.0 * pen.alpha) as u8)),
    );
    pen.text(&c.label, knob, r * 0.40 * 0.8, 0.7);
}

/// The two crosses, cardinal over diagonal, that the mark is made of.
fn dpad(pen: &Pen<'_>, g: &Geometry, state: Option<&ControllerState>, selected: bool) {
    let bits = state.map_or(0, |s| s.buttons)
        & (buttons::DPAD_UP | buttons::DPAD_DOWN | buttons::DPAD_LEFT | buttons::DPAD_RIGHT);
    let r = g.radius();
    let arm = r * 0.46;
    let lit = |mask: u16| bits & mask == mask;

    let turned = Pen {
        sin: (pen.sin.atan2(pen.cos) + std::f32::consts::FRAC_PI_4).sin(),
        cos: (pen.sin.atan2(pen.cos) + std::f32::consts::FRAC_PI_4).cos(),
        ..*pen
    };
    // Turned an eighth clockwise, "up" becomes up-right, and so on round.
    let diagonals = [
        buttons::DPAD_UP | buttons::DPAD_RIGHT,
        buttons::DPAD_RIGHT | buttons::DPAD_DOWN,
        buttons::DPAD_DOWN | buttons::DPAD_LEFT,
        buttons::DPAD_LEFT | buttons::DPAD_UP,
    ];
    cross(
        &turned,
        g.centre,
        r * 0.86,
        arm * 0.66,
        0.8,
        diagonals.map(lit),
        pen.stroke(1.5, white(OUTLINE, pen.alpha * 0.7)),
    );
    let cardinals = [
        buttons::DPAD_UP,
        buttons::DPAD_RIGHT,
        buttons::DPAD_DOWN,
        buttons::DPAD_LEFT,
    ];
    cross(
        pen,
        g.centre,
        r,
        arm,
        1.0,
        cardinals.map(lit),
        pen.edge(bits != 0, selected, 1.0),
    );
    let c = arm * 0.16;
    pen.polygon(
        &rounded(Rect::from_center_size(g.centre, Vec2::splat(c)), [0.0; 4]),
        white(OUTLINE, pen.alpha * 0.75),
        Stroke::NONE,
    );
}

/// One plus, as four arms and a centre so nothing translucent overlaps, and a
/// single outline so there are no seams. `lit` is up, right, down, left.
fn cross(
    pen: &Pen<'_>,
    centre: Pos2,
    half: f32,
    arm: f32,
    factor: f32,
    lit: [bool; 4],
    stroke: Stroke,
) {
    let w = arm / 2.0;
    let round = arm * 0.32;
    let idle = white(IDLE, pen.alpha * factor);
    pen.polygon(
        &rounded(Rect::from_center_size(centre, Vec2::splat(arm)), [0.0; 4]),
        idle,
        Stroke::NONE,
    );
    let mut outline = Vec::new();
    for (i, on) in lit.into_iter().enumerate() {
        let (sin, cos) = (std::f32::consts::FRAC_PI_2 * i as f32).sin_cos();
        // Drawn pointing up, then turned into place.
        let turn = |p: Pos2| centre + vec2(p.x * cos - p.y * sin, p.x * sin + p.y * cos);
        let up = Rect::from_min_max(pos2(-w, -half), pos2(w, -w));
        let points: Vec<Pos2> = rounded(up, [round, round, 0.0, 0.0])
            .into_iter()
            .map(turn)
            .collect();
        pen.polygon(&points, idle, Stroke::NONE);
        if on {
            pen.polygon(&points, white(PRESSED, pen.alpha), Stroke::NONE);
        }
        // Everything but the arm's inner edge, whose two corners the
        // neighbouring arms share.
        outline.extend_from_slice(&points[..points.len() - 1]);
    }
    let outline = outline.into_iter().map(|p| pen.at(p)).collect();
    pen.painter.add(egui::Shape::closed_line(outline, stroke));
}

/// The largest phone of this shape that fits, body and screen. The screen is
/// where the controller goes.
pub fn phone(painter: &Painter, within: Rect, aspect: f32) -> Rect {
    let bezel = (within.size().min_elem() * 0.022).clamp(2.0, 10.0);
    let room = within.shrink(bezel);
    let size = if room.width() / room.height() > aspect {
        vec2(room.height() * aspect, room.height())
    } else {
        vec2(room.width(), room.width() / aspect)
    };
    let screen = Rect::from_center_size(within.center(), size);
    let round = (screen.size().min_elem() * 0.07).clamp(3.0, 24.0);
    painter.rect(
        screen.expand(bezel),
        round + bezel,
        brand::NIGHT,
        Stroke::new(1.0_f32, brand::NIGHT_LINE),
        egui::StrokeKind::Inside,
    );
    screen
}

#[cfg(test)]
mod tests {
    use super::*;
    use pp_core::layout::Layout;

    fn standard() -> Layout {
        crate::standard_layout()
    }

    #[test]
    fn geometry_matches_the_apps_rule() {
        let l = standard();
        let area = Rect::from_min_size(pos2(10.0, 20.0), vec2(915.0, 412.0));
        let a = l.landscape.iter().find(|c| c.id == "a").unwrap();
        let g = geometry(a, area);
        assert!((g.centre.x - (10.0 + 0.625 * 915.0)).abs() < 0.01);
        assert!((g.centre.y - (20.0 + 0.80 * 412.0)).abs() < 0.01);
        assert!((g.size.y - 0.115 * 412.0).abs() < 0.01);
        assert!(g.hit(a, g.centre, 1.0));
        assert!(!g.hit(a, g.centre + vec2(g.radius() * 1.2, 0.0), 1.0));
    }

    #[test]
    fn rounded_corners_stay_inside_the_rectangle() {
        let r = Rect::from_min_max(pos2(0.0, 0.0), pos2(40.0, 20.0));
        for p in rounded(r, [30.0, 5.0, 0.0, 8.0]) {
            assert!(r.expand(0.01).contains(p), "{p:?}");
        }
        assert_eq!(rounded(r, [0.0; 4]).len(), 4);
        // A pill, where the corners meet.
        let pill = rounded(r, [10.0; 4]);
        for i in 0..pill.len() {
            assert!(pill[i].distance(pill[(i + 1) % pill.len()]) > 0.05);
        }
    }

    #[test]
    fn a_trigger_fills_inside_its_own_corners() {
        let r = Rect::from_min_max(pos2(0.0, 0.0), pos2(20.0, 40.0));
        let outline = rounded(r, [8.0; 4]);
        let sliver = below(&outline, 39.0);
        assert!(sliver
            .iter()
            .all(|p| p.y >= 39.0 && p.x > 2.0 && p.x < 18.0));
        assert_eq!(below(&outline, -1.0), outline);
        assert!(below(&outline, 41.0).is_empty());
    }
}
