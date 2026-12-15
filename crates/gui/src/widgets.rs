//! The controls the mixer draws itself: the fader, the meter, the limiter's
//! ceiling handle, the pan slider, lights, switches, and toggle and routing
//! buttons.
//!
//! Faders and meters share one scale ([`db_to_t`]), from the bottom of the
//! fader's range to its top, so a meter's reading lines up with the fader
//! beside it.

use crate::theme;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, Response, Sense, Stroke, Ui};
use weir_protocol::{Limiter, GAIN_MAX_DB, GAIN_MIN_DB};

/// Where a level sits on the shared scale: 0 at the bottom of the fader's
/// Which way the mouse wheel turned this frame: above zero for up, below
/// for down. Only its sign is used, to step a value.
pub fn wheel(ui: &Ui) -> f32 {
    ui.input(|i| {
        i.events
            .iter()
            .map(|e| match e {
                egui::Event::MouseWheel { delta, .. } => delta.y,
                _ => 0.0,
            })
            .sum()
    })
}

/// range, 1 at the top. Linear in dB, as on a mixing desk.
pub fn db_to_t(db: f32) -> f32 {
    ((db - GAIN_MIN_DB) / (GAIN_MAX_DB - GAIN_MIN_DB)).clamp(0.0, 1.0)
}

/// The level at a point on the shared scale.
fn t_to_db(t: f32) -> f32 {
    GAIN_MIN_DB + t.clamp(0.0, 1.0) * (GAIN_MAX_DB - GAIN_MIN_DB)
}

/// A vertical fader. Drag to move, scroll for 1 dB steps, double-click to
/// reset to 0 dB, hold Shift while dragging for fine control. `fill` colors
/// the track below the handle.
pub fn fader(ui: &mut Ui, value_db: &mut f32, height: f32, fill: Color32) -> Response {
    let width = theme::FADER_W;
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    let handle_h = 16.0;
    let track_top = rect.top() + handle_h / 2.0;
    let track_bottom = rect.bottom() - handle_h / 2.0;
    let travel = (track_bottom - track_top).max(1.0);

    let mut changed = false;
    if response.double_clicked() {
        *value_db = 0.0;
        changed = true;
    } else if response.dragged() {
        let fine = ui.input(|i| i.modifiers.shift);
        let dy = response.drag_delta().y * if fine { 0.2 } else { 1.0 };
        let dt = -dy / travel;
        let new = t_to_db(db_to_t(*value_db) + dt);
        if new != *value_db {
            *value_db = new;
            changed = true;
        }
    }
    if response.hovered() {
        let scroll = wheel(ui);
        if scroll != 0.0 {
            let step = if scroll > 0.0 { 1.0 } else { -1.0 };
            *value_db = (*value_db + step).clamp(GAIN_MIN_DB, GAIN_MAX_DB);
            changed = true;
        }
    }
    if changed {
        response.mark_changed();
    }

    let painter = ui.painter();
    let track = Rect::from_min_max(
        pos2(rect.center().x - 4.0, track_top),
        pos2(rect.center().x + 4.0, track_bottom),
    );
    painter.rect_filled(track, CornerRadius::same(3), theme::p().track);
    // Ticks.
    for db in [12.0, 0.0, -12.0, -24.0, -36.0, -48.0, -60.0] {
        let y = track_bottom - db_to_t(db) * travel;
        let long = db == 0.0;
        painter.hline(
            (track.right() + 2.0)..=(track.right() + if long { 8.0 } else { 5.0 }),
            y,
            Stroke::new(
                1.0_f32,
                if long {
                    theme::p().text_dim
                } else {
                    theme::p().button_off
                },
            ),
        );
    }
    let y = track_bottom - db_to_t(*value_db) * travel;
    // Filled part below the handle.
    let fill_rect = Rect::from_min_max(pos2(track.left(), y), pos2(track.right(), track_bottom));
    painter.rect_filled(fill_rect, CornerRadius::same(3), fill.linear_multiply(0.6));
    // Handle.
    let handle = Rect::from_center_size(pos2(rect.center().x, y), vec2(width - 4.0, handle_h));
    let handle_color = if response.dragged() || response.hovered() {
        theme::p().handle_hover
    } else {
        theme::p().fader_handle
    };
    painter.rect_filled(handle, CornerRadius::same(4), handle_color);
    painter.hline(
        handle.x_range().shrink(4.0),
        y,
        Stroke::new(1.5_f32, theme::p().track),
    );
    response.on_hover_text(format!(
        "{:+.1} dB\nDrag, scroll, double-click to reset, Shift for fine control",
        value_db
    ))
}

/// Width a meter takes for a given channel count, so callers can lay out
/// around it before drawing.
pub fn meter_width(channels: usize) -> f32 {
    let n = channels.max(1);
    let (bar_w, gap) = meter_metrics(n);
    n as f32 * (bar_w + gap) + gap
}

/// Room a meter leaves above and below its scale.
const METER_INSET: f32 = 8.0;

/// Where a level sits on a meter drawn in `rect`. Anything drawn next to a
/// meter uses this so it lines up with the meter's own scale.
pub fn meter_y(rect: Rect, db: f32) -> f32 {
    let top = rect.top() + METER_INSET;
    let bottom = rect.bottom() - METER_INSET;
    bottom - db_to_t(db) * (bottom - top).max(1.0)
}

/// The width of each bar of a meter with `n` channels, and the gap between
/// them: narrower bars once there are more than two.
fn meter_metrics(n: usize) -> (f32, f32) {
    if n <= 2 {
        (9.0, 2.0)
    } else {
        (6.0, 2.0)
    }
}

/// The colors a meter is drawn in: one per band from the bottom up, and
/// the levels where each gives way to the next.
#[derive(Debug, Clone, PartialEq)]
pub struct MeterPaint {
    pub colors: Vec<Color32>,
    pub breaks_db: Vec<f32>,
}

impl MeterPaint {
    /// Weir's own colors in the theme's shades: green, yellow from -12 dB,
    /// red from 0 dB.
    pub fn theme() -> Self {
        let p = theme::p();
        Self {
            colors: vec![p.meter_green, p.meter_yellow, p.meter_red],
            breaks_db: vec![-12.0, 0.0],
        }
    }

    /// The colors of `scheme`; the theme's for Weir's own.
    pub fn of(scheme: &weir_protocol::MeterColors) -> Self {
        if scheme.builtin || scheme.problem().is_some() {
            return Self::theme();
        }
        Self {
            colors: scheme
                .rgb()
                .into_iter()
                .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                .collect(),
            breaks_db: scheme.breaks_db.clone(),
        }
    }

    /// The color of a level.
    pub fn color_at(&self, db: f32) -> Color32 {
        let band = self.breaks_db.iter().take_while(|b| db >= **b).count();
        self.colors
            .get(band)
            .or(self.colors.last())
            .copied()
            .unwrap_or(Color32::GRAY)
    }

    /// Each band's color with the levels it spans, from the bottom up.
    pub fn bands(&self) -> impl Iterator<Item = (f32, f32, Color32)> + '_ {
        self.colors.iter().enumerate().map(|(k, c)| {
            let lo = if k == 0 {
                f32::NEG_INFINITY
            } else {
                self.breaks_db[k - 1]
            };
            let hi = self.breaks_db.get(k).copied().unwrap_or(f32::INFINITY);
            (lo, hi, *c)
        })
    }
}

/// A multi-channel peak meter with peak-hold marks, colored by `paint`.
/// Levels in dBFS.
pub fn meter(
    ui: &mut Ui,
    levels_db: &[f32],
    peaks_db: &[f32],
    height: f32,
    paint: &MeterPaint,
) -> Response {
    let n = levels_db.len().max(1);
    let (bar_w, gap) = meter_metrics(n);
    let width = meter_width(n);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(3), theme::p().track);
    let top = rect.top() + METER_INSET;
    let bottom = rect.bottom() - METER_INSET;
    let y_of = |db: f32| meter_y(rect, db);
    let y_red = y_of(0.0);
    for (i, &lvl) in levels_db.iter().enumerate() {
        let x0 = rect.left() + gap + i as f32 * (bar_w + gap);
        let x1 = x0 + bar_w;
        let y = y_of(lvl);
        if y < bottom {
            // Each band's part of the bar, up to the level.
            for (lo, hi, color) in paint.bands() {
                let seg_bottom = y_of(lo).min(bottom);
                let seg_top = y_of(hi).max(y);
                if seg_top < seg_bottom {
                    painter.rect_filled(
                        Rect::from_min_max(pos2(x0, seg_top), pos2(x1, seg_bottom)),
                        CornerRadius::ZERO,
                        color,
                    );
                }
            }
        }
        if let Some(&pk) = peaks_db.get(i) {
            if pk > GAIN_MIN_DB {
                let py = y_of(pk);
                painter.hline(x0..=x1, py, Stroke::new(2.0_f32, paint.color_at(pk)));
            }
        }
    }
    // Segment lines for the LED look.
    let mut y = bottom;
    while y > top {
        painter.hline(
            rect.x_range().shrink(1.0),
            y,
            Stroke::new(1.0_f32, theme::p().track.linear_multiply(0.9)),
        );
        y -= 4.0;
    }
    painter.hline(
        rect.x_range().shrink(1.0),
        y_red,
        Stroke::new(1.0_f32, theme::p().text_dim.linear_multiply(0.5)),
    );
    let text = levels_db
        .iter()
        .map(|l| {
            if *l <= GAIN_MIN_DB {
                "-inf".to_string()
            } else {
                format!("{l:.1}")
            }
        })
        .collect::<Vec<_>>()
        .join(" / ");
    response.on_hover_text(format!("{text} dBFS"))
}

/// The safety limiter's ceiling: a handle in a narrow column left of a
/// meter, pointing at the level the limiter holds the strip or bus (`what`)
/// under. Drag it anywhere on the meter's scale, scroll for half-decibel
/// steps, and double-click to put it back at -1 dB. While the limiter is
/// turning it down, an amber bar hangs from the handle, as long as the
/// reduction on the meter's scale. Give it the meter's height so the two
/// share a scale.
pub fn ceiling_handle(
    ui: &mut Ui,
    ceiling_db: &mut f32,
    enabled: bool,
    reduction_db: f32,
    height: f32,
    what: &str,
) -> Response {
    let (rect, mut response) =
        ui.allocate_exact_size(vec2(theme::CEILING_W, height), Sense::click_and_drag());
    let mut changed = false;
    if response.double_clicked() {
        *ceiling_db = Limiter::default().ceiling_db;
        changed = true;
    } else if response.dragged() {
        if let Some(p) = response.interact_pointer_pos() {
            let top = rect.top() + METER_INSET;
            let bottom = rect.bottom() - METER_INSET;
            let t = (bottom - p.y) / (bottom - top).max(1.0);
            let db = (t_to_db(t) * 2.0).round() / 2.0;
            if db != *ceiling_db {
                *ceiling_db = db;
                changed = true;
            }
        }
    }
    if response.hovered() {
        let scroll = wheel(ui);
        if scroll != 0.0 {
            let step = if scroll > 0.0 { 0.5 } else { -0.5 };
            *ceiling_db = (*ceiling_db + step).clamp(GAIN_MIN_DB, GAIN_MAX_DB);
            changed = true;
        }
    }
    if changed {
        response.mark_changed();
    }

    let painter = ui.painter();
    let y = meter_y(rect, *ceiling_db);
    if enabled && reduction_db < -0.05 {
        let per_db = (rect.height() - 2.0 * METER_INSET) / (GAIN_MAX_DB - GAIN_MIN_DB);
        let end = (y + -reduction_db * per_db).min(rect.bottom() - METER_INSET);
        painter.rect_filled(
            Rect::from_min_max(pos2(rect.left() + 1.0, y), pos2(rect.left() + 4.0, end)),
            CornerRadius::same(1),
            theme::p().limit,
        );
    }
    let active = response.hovered() || response.dragged();
    let color = match (enabled, active) {
        (true, true) => theme::p().handle_hover,
        (true, false) => theme::p().limit,
        (false, true) => theme::p().text,
        (false, false) => theme::p().button_off.linear_multiply(1.6),
    };
    let tip = pos2(rect.right() - 1.0, y);
    let points = vec![
        tip,
        pos2(rect.left() + 3.0, y - 5.0),
        pos2(rect.left() + 3.0, y + 5.0),
    ];
    if enabled {
        painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
    } else {
        painter.add(egui::Shape::closed_line(
            points,
            Stroke::new(1.0_f32, color),
        ));
    }
    let state = if !enabled {
        format!("Safety limiter off: nothing stops this {what} going over 0 dB.")
    } else if reduction_db < -0.05 {
        format!(
            "Safety limiter: ceiling {:+.1} dB, turning the {what} down by {:.1} dB",
            ceiling_db, -reduction_db
        )
    } else {
        format!("Safety limiter: ceiling {:+.1} dB", ceiling_db)
    };
    response.on_hover_text(format!(
        "{state}\nDrag to move the ceiling, scroll for 0.5 dB steps, double-click for -1 dB, \
         right-click to switch the limiter on or off"
    ))
}

/// A dashed line across a meter at the limiter's ceiling.
pub fn ceiling_line(ui: &Ui, meter: Rect, ceiling_db: f32) {
    let y = meter_y(meter, ceiling_db);
    ui.painter().extend(egui::Shape::dashed_line(
        &[pos2(meter.left() + 1.0, y), pos2(meter.right() - 1.0, y)],
        Stroke::new(1.0_f32, theme::p().limit),
        3.0,
        2.0,
    ));
}

/// A small labeled indicator light, lit in `color`. Clickable, for lights
/// that latch until cleared.
pub fn lamp(ui: &mut Ui, label: &str, lit: bool, color: Color32) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(theme::LAMP_W, theme::LAMP_H), Sense::click());
    let painter = ui.painter();
    let (fill, text) = if lit {
        (color, theme::p().lamp_on_text)
    } else {
        (theme::p().lamp_off, theme::p().lamp_off_text)
    };
    painter.rect_filled(rect, CornerRadius::same(3), fill);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(9.0),
        text,
    );
    response
}

/// Where a meter's scale has a number. Bare numbers: the unit is on the
/// peak number above the meter.
const SCALE_MARKS: [f32; 7] = [6.0, 0.0, -6.0, -12.0, -24.0, -36.0, -48.0];

/// A meter's dB scale, `height` tall to stand beside a meter of that
/// height, its numbers right-aligned against the meter.
pub fn meter_scale(ui: &mut Ui, height: f32) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(theme::METER_SCALE_W, height), Sense::hover());
    let painter = ui.painter();
    let color = theme::p().text_dim;
    for db in SCALE_MARKS {
        let y = meter_y(rect, db);
        painter.hline(
            (rect.right() - 3.0)..=rect.right(),
            y,
            Stroke::new(1.0_f32, color.linear_multiply(0.6)),
        );
        let text = if db > 0.0 {
            format!("+{db:.0}")
        } else {
            format!("{db:.0}")
        };
        painter.text(
            pos2(rect.right() - 5.0, y),
            Align2::RIGHT_CENTER,
            text,
            FontId::proportional(9.0),
            color,
        );
    }
    response
}

/// A peak level in words, unit and all: "-8.4 dB", "+0.6 dB", "-inf dB".
pub fn peak_text(db: f32) -> String {
    if db <= GAIN_MIN_DB {
        "-inf dB".into()
    } else if db >= 0.05 {
        format!("+{db:.1} dB")
    } else if db > -0.05 {
        // Rounds to zero: "-0.0 dB" would read oddly.
        "0.0 dB".into()
    } else {
        format!("{db:.1} dB")
    }
}

/// A level as a number in a small box at `rect`, red at full scale and
/// over. With `clickable`, it can be clicked, to start a peak again. Drawn
/// where it is put, without taking a place in the layout, so it can sit
/// over a meter drawn after it was given room.
pub fn peak_number(ui: &mut Ui, id: egui::Id, rect: Rect, db: f32, clickable: bool) -> Response {
    let sense = if clickable {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    let p = theme::p();
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(3), p.track);
    let border = if clickable && response.hovered() {
        p.handle_hover
    } else {
        p.button_off
    };
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    let color = if db >= 0.0 { p.meter_red } else { p.text };
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        peak_text(db),
        FontId::monospace(10.0),
        color,
    );
    response
}

/// Small horizontal pan / balance control. Double-click to center.
pub fn pan_slider(ui: &mut Ui, value: &mut f32, width: f32) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 14.0), Sense::click_and_drag());
    let mut changed = false;
    if response.double_clicked() {
        *value = 0.0;
        changed = true;
    } else if response.dragged() {
        let dx = response.drag_delta().x / (width - 12.0) * 2.0;
        let new = (*value + dx).clamp(-1.0, 1.0);
        if new != *value {
            *value = new;
            changed = true;
        }
    }
    if changed {
        response.mark_changed();
    }
    let painter = ui.painter();
    let track = rect.shrink2(vec2(6.0, 5.0));
    painter.rect_filled(track, CornerRadius::same(2), theme::p().track);
    painter.vline(
        track.center().x,
        track.y_range(),
        Stroke::new(1.0_f32, theme::p().text_dim),
    );
    let x = track.left() + (*value + 1.0) / 2.0 * track.width();
    painter.circle_filled(
        pos2(x, rect.center().y),
        5.0,
        if response.hovered() {
            theme::p().handle_hover
        } else {
            theme::p().fader_handle
        },
    );
    painter.text(
        pos2(rect.left() + 1.0, rect.center().y),
        Align2::LEFT_CENTER,
        "L",
        FontId::proportional(9.0),
        theme::p().text_dim,
    );
    painter.text(
        pos2(rect.right() - 1.0, rect.center().y),
        Align2::RIGHT_CENTER,
        "R",
        FontId::proportional(9.0),
        theme::p().text_dim,
    );
    let label = if value.abs() < 0.005 {
        "center".to_string()
    } else if *value < 0.0 {
        format!("{:.0}% left", -*value * 100.0)
    } else {
        format!("{:.0}% right", *value * 100.0)
    };
    response.on_hover_text(format!("Pan: {label}\nDrag, double-click to center"))
}

/// A compact on/off button with a colored "on" state.
///
/// Its text stays on one line, cut short when it does not fit: these sit
/// in fixed slots, and a wider desktop font once wrapped "Show mix on
/// faders" onto two lines, taking the room the bus's list below needed.
pub fn toggle(ui: &mut Ui, label: &str, on: bool, on_color: Color32, size: egui::Vec2) -> Response {
    let text = egui::RichText::new(label).size(11.0).strong().color(if on {
        theme::p().on_text
    } else {
        theme::p().text
    });
    let fill = if on { on_color } else { theme::p().button_off };
    ui.add(
        egui::Button::new(text)
            .fill(fill)
            .min_size(size)
            .truncate()
            .corner_radius(4),
    )
}

/// The second line of a routing button.
pub enum RouteNote {
    /// The strip's level in that mix, when it is not 0 dB.
    Level(String),
    /// How far ducking is turning the strip down in that mix right now, in
    /// dB (a positive number).
    Ducked(f32),
}

/// A routing button: the bus's short name, and underneath it a
/// [`RouteNote`] when there is something to say. `ring` outlines it, for the
/// bus whose mix the faders are showing or one being ducked.
pub fn route_button(
    ui: &mut Ui,
    label: &str,
    note: Option<RouteNote>,
    on: bool,
    on_color: Color32,
    size: egui::Vec2,
    ring: Option<Color32>,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    let fill = if on {
        on_color
    } else if response.hovered() {
        theme::p().hover_fill
    } else {
        theme::p().button_off
    };
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    if let Some(ring) = ring {
        painter.rect_stroke(
            rect.expand(1.0),
            CornerRadius::same(5),
            Stroke::new(2.0_f32, ring),
            egui::StrokeKind::Outside,
        );
    }
    let color = if on {
        theme::p().on_text
    } else {
        theme::p().text
    };
    match note {
        Some(note) => {
            painter.text(
                pos2(rect.center().x, rect.top() + rect.height() * 0.32),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(11.0),
                color,
            );
            let y = rect.top() + rect.height() * 0.72;
            match note {
                RouteNote::Level(text) => {
                    painter.text(
                        pos2(rect.center().x, y),
                        Align2::CENTER_CENTER,
                        text,
                        FontId::proportional(9.5),
                        color,
                    );
                }
                RouteNote::Ducked(db) => {
                    // A drawn arrow: the fonts do not all have one.
                    let text = format!("{db:.0}");
                    let galley = painter.layout_no_wrap(text, FontId::proportional(9.5), color);
                    let arrow_w = 7.0;
                    let left = rect.center().x - (arrow_w + 2.0 + galley.size().x) / 2.0;
                    let ax = left + arrow_w / 2.0;
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            pos2(ax - 3.5, y - 2.5),
                            pos2(ax + 3.5, y - 2.5),
                            pos2(ax, y + 3.0),
                        ],
                        color,
                        Stroke::NONE,
                    ));
                    painter.galley(
                        pos2(left + arrow_w + 2.0, y - galley.size().y / 2.0),
                        galley,
                        color,
                    );
                }
            }
        }
        None => {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(11.0),
                color,
            );
        }
    }
    response
}

/// A level for a route button: whole dB where it is whole, else a tenth.
pub fn short_db(db: f32) -> String {
    let sign = if db < 0.0 { "−" } else { "+" };
    let a = db.abs();
    if (a - a.round()).abs() < 0.05 {
        format!("{sign}{a:.0} dB")
    } else {
        format!("{sign}{a:.1} dB")
    }
}

/// A compact horizontal volume control, used for application streams where
/// there is no room for a full fader. Double-click resets to 0 dB.
pub fn mini_volume(ui: &mut Ui, value_db: &mut f32, width: f32, muted: bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 12.0), Sense::click_and_drag());
    let mut changed = false;
    if response.double_clicked() {
        *value_db = 0.0;
        changed = true;
    } else if response.dragged() {
        let dt = response.drag_delta().x / (width - 8.0).max(1.0);
        let new = t_to_db(db_to_t(*value_db) + dt);
        if new != *value_db {
            *value_db = new;
            changed = true;
        }
    }
    if response.hovered() {
        let scroll = wheel(ui);
        if scroll != 0.0 {
            *value_db =
                (*value_db + if scroll > 0.0 { 1.0 } else { -1.0 }).clamp(GAIN_MIN_DB, GAIN_MAX_DB);
            changed = true;
        }
    }
    if changed {
        response.mark_changed();
    }

    let painter = ui.painter();
    let track = rect.shrink2(vec2(0.0, 4.0));
    painter.rect_filled(track, CornerRadius::same(2), theme::p().track);
    let t = db_to_t(*value_db);
    let fill_w = (track.width() * t).max(0.0);
    if fill_w > 0.0 {
        let fill = Rect::from_min_size(track.min, vec2(fill_w, track.height()));
        let color = if muted {
            theme::p().text_dim
        } else {
            theme::p().fader.linear_multiply(0.8)
        };
        painter.rect_filled(fill, CornerRadius::same(2), color);
    }
    let x = track.left() + fill_w;
    painter.circle_filled(
        pos2(x.clamp(track.left(), track.right()), rect.center().y),
        4.0,
        if response.hovered() {
            theme::p().handle_hover
        } else {
            theme::p().fader_handle
        },
    );
    response.on_hover_text(format!(
        "{:+.1} dB{}\nDrag, scroll, double-click to reset",
        value_db,
        if muted { " (muted)" } else { "" }
    ))
}

/// The system volume of one of Weir's devices, as a pill-shaped bar with
/// a speaker, `label` and the percentage on it. Its shape, its color and
/// its words set it apart from applications' thin green sliders. Drag or
/// scroll to change it, double-click for 100%; a click is left to the
/// caller. `percent` is on the system's own scale. `warn` draws it in the
/// warning color, for a volume nobody here asked for.
pub fn system_pill(
    ui: &mut Ui,
    percent: &mut f32,
    width: f32,
    label: &str,
    muted: bool,
    warn: bool,
) -> Response {
    const H: f32 = 18.0;
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, H), Sense::click_and_drag());
    let mut changed = false;
    if response.double_clicked() {
        *percent = 100.0;
        changed = true;
    } else if response.dragged() {
        let step = response.drag_delta().x / width.max(1.0) * 100.0;
        if step != 0.0 {
            *percent = (*percent + step).clamp(0.0, 100.0);
            changed = true;
        }
    }
    if response.hovered() {
        let scroll = wheel(ui);
        if scroll != 0.0 {
            *percent = (*percent + if scroll > 0.0 { 5.0 } else { -5.0 }).clamp(0.0, 100.0);
            changed = true;
        }
    }
    if changed {
        response.mark_changed();
    }

    let p = theme::p();
    let tone = if warn { p.warning } else { p.system };
    let painter = ui.painter();
    let round = CornerRadius::same((H / 2.0) as u8);
    painter.rect_filled(rect, round, p.track);
    let fill_w = rect.width() * (*percent / 100.0).clamp(0.0, 1.0);
    if fill_w >= 1.0 {
        let fill = Rect::from_min_size(rect.min, vec2(fill_w, H));
        let strength = if muted { 0.12 } else { 0.4 };
        painter.rect_filled(fill, round, tone.gamma_multiply(strength));
    }
    let edge = if response.hovered() || response.dragged() {
        tone
    } else {
        tone.gamma_multiply(0.75)
    };
    painter.rect_stroke(
        rect,
        round,
        Stroke::new(1.0_f32, edge),
        egui::StrokeKind::Inside,
    );

    // A speaker: a box and a cone, then a wave, or a cross when muted.
    let text = if warn { p.warning } else { p.text };
    let x = rect.left() + 7.0;
    let y = rect.center().y;
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(x, y - 1.8),
            pos2(x + 2.2, y - 1.8),
            pos2(x + 5.0, y - 4.2),
            pos2(x + 5.0, y + 4.2),
            pos2(x + 2.2, y + 1.8),
            pos2(x, y + 1.8),
        ],
        text,
        Stroke::NONE,
    ));
    let wave = Stroke::new(1.1_f32, text);
    if muted {
        painter.line_segment([pos2(x + 6.8, y - 2.2), pos2(x + 10.6, y + 2.2)], wave);
        painter.line_segment([pos2(x + 6.8, y + 2.2), pos2(x + 10.6, y - 2.2)], wave);
    } else {
        let arc: Vec<_> = (-4..=4)
            .map(|k| {
                let a = k as f32 * 0.17;
                pos2(x + 5.4 + 3.6 * a.cos(), y + 3.6 * a.sin())
            })
            .collect();
        painter.add(egui::Shape::line(arc, wave));
    }

    let value = if muted {
        "muted".to_string()
    } else {
        format!("{:.0}%", *percent)
    };
    let value = painter.layout_no_wrap(value, FontId::proportional(10.0), text);
    let value_x = rect.right() - 8.0 - value.size().x;
    painter.galley(pos2(value_x, y - value.size().y / 2.0), value, text);
    let label_x = x + 14.0;
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_string(),
        FontId::proportional(10.0),
        text,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((value_x - 4.0 - label_x).max(0.0));
    let label = painter.layout_job(job);
    painter.galley(pos2(label_x, y - label.size().y / 2.0), label, text);
    response
}

/// A small on/off switch, sliding over when clicked.
pub fn switch(ui: &mut Ui, on: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(32.0, 18.0), Sense::click());
    let t = ui.ctx().animate_bool(response.id, on);
    let p = theme::p();
    let fill = if on { p.accent } else { p.button_off };
    let painter = ui.painter();
    painter.rect_filled(rect, 9.0, fill);
    let x = egui::lerp((rect.left() + 9.0)..=(rect.right() - 9.0), t);
    let knob = if on { Color32::WHITE } else { p.text_dim };
    painter.circle_filled(pos2(x, rect.center().y), 6.5, knob);
    if response.hovered() {
        painter.rect_stroke(
            rect,
            9.0,
            Stroke::new(1.0_f32, p.text_dim),
            egui::StrokeKind::Inside,
        );
    }
    response
}

/// Six dots in two columns, the usual sign that something can be picked up.
pub fn grip(ui: &mut Ui, hovered: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(8.0, 12.0), Sense::hover());
    let color = if hovered {
        theme::p().text
    } else {
        theme::p().text_dim
    };
    for col in 0..2 {
        for row in 0..3 {
            let c = rect.left_center() + vec2(2.0 + 4.0 * col as f32, 4.0 * (row as f32 - 1.0));
            ui.painter().circle_filled(c, 1.2, color);
        }
    }
}

/// Where something at `from` goes when dropped before (or, with `after`,
/// after) whatever is at `index`, counted once it has been taken out; `None`
/// when that is where it already is.
pub fn drop_index(from: usize, index: usize, after: bool) -> Option<usize> {
    let mut to = index + usize::from(after);
    if from < to {
        to -= 1;
    }
    (to != from).then_some(to)
}

/// egui closes a menu on any click, inside it as well as outside, so
/// clicking a field in one to type into it closed the menu first. Menus
/// holding fields or a color picker close only on a click outside them, on
/// Esc, or when one of their items calls `ui.close()`, as each of their
/// buttons must.
const FIELD_MENU_CLOSE: egui::PopupCloseBehavior = egui::PopupCloseBehavior::CloseOnClickOutside;

/// A menu button whose menu holds fields: see [`FIELD_MENU_CLOSE`]. Its
/// submenus close the same way.
pub fn field_menu(ui: &mut Ui, text: &str, add_contents: impl FnOnce(&mut Ui)) {
    egui::containers::menu::MenuButton::new(text)
        .config(egui::containers::menu::MenuConfig::new().close_behavior(FIELD_MENU_CLOSE))
        .ui(ui, add_contents);
}

/// A right-click menu holding fields: see [`FIELD_MENU_CLOSE`].
pub fn field_context_menu(r: &Response, add_contents: impl FnOnce(&mut Ui)) {
    egui::Popup::context_menu(r)
        .close_behavior(FIELD_MENU_CLOSE)
        .show(add_contents);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropping_moves_to_the_side_it_is_dropped_on() {
        // Four in a row; the first dropped on the right half of the third
        // lands after it.
        assert_eq!(drop_index(0, 2, true), Some(2));
        // The last dropped on the left half of the first.
        assert_eq!(drop_index(3, 0, false), Some(0));
        // Dropped on either side of itself, or just after the one before:
        // nowhere to go.
        assert_eq!(drop_index(1, 1, false), None);
        assert_eq!(drop_index(1, 1, true), None);
        assert_eq!(drop_index(1, 0, true), None);
    }

    #[test]
    fn the_scale_runs_the_fader_range() {
        assert_eq!(db_to_t(GAIN_MIN_DB), 0.0);
        assert_eq!(db_to_t(GAIN_MAX_DB), 1.0);
        assert_eq!(db_to_t(GAIN_MAX_DB + 10.0), 1.0);
        assert!((t_to_db(db_to_t(-18.0)) + 18.0).abs() < 1e-4);
    }

    #[test]
    fn route_levels_are_short() {
        assert_eq!(short_db(-3.0), "−3 dB");
        assert_eq!(short_db(1.5), "+1.5 dB");
        assert_eq!(short_db(-6.04), "−6 dB");
    }

    #[test]
    fn meters_widen_with_their_channels() {
        assert!(meter_width(2) > meter_width(1));
        assert!(meter_width(8) > meter_width(2));
        assert_eq!(meter_width(0), meter_width(1));
    }
}
