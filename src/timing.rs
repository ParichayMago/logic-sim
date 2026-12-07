//! The timing diagram: the levels of the signals you pick, one row each, one
//! column per step.
//!
//! A step is one change you make or the clock makes: an edge of the running
//! clocks, a click that steps a clock, or a click that flips a switch. Edits
//! to the wiring and undo are not steps; they only correct the newest column,
//! which always shows the circuit as it is now.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, vec2};

use crate::circuit::{Circuit, ComponentKind, OutputPin};

/// Columns kept; older ones are dropped as new ones arrive.
const MAX_COLUMNS: usize = 2000;

const DEFAULT_COLUMN_WIDTH: f32 = 26.0;
const MIN_COLUMN_WIDTH: f32 = 2.0;
const MAX_COLUMN_WIDTH: f32 = 80.0;
const ZOOM_STEP: f32 = 1.5;
const ROW_HEIGHT: f32 = 34.0;
const AXIS_HEIGHT: f32 = 18.0;
const LABEL_WIDTH: f32 = 150.0;
const REMOVE_SIZE: f32 = 18.0;
const MARKER_COLORS: [Color32; 2] = [
    Color32::from_rgb(255, 170, 60),
    Color32::from_rgb(110, 170, 255),
];
const MARKER_NAMES: [&str; 2] = ["A", "B"];

struct Trace {
    pin: OutputPin,
    /// One entry per column; `None` before the signal was picked.
    levels: Vec<Option<bool>>,
}

/// Everything the picture needs, copied out of a [`Timing`].
pub struct Snapshot {
    /// One per row, top first.
    pub names: Vec<String>,
    /// Each row's level in every kept column, oldest first.
    pub levels: Vec<Vec<Option<bool>>>,
    /// The step of the first column.
    pub first_step: usize,
    pub markers: [Option<usize>; 2],
}

/// Zoom buttons and the like, applied the next time the diagram is drawn,
/// when its width is known.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewCommand {
    ZoomIn,
    ZoomOut,
    Fit,
    Latest,
}

pub struct Timing {
    traces: Vec<Trace>,
    /// Columns recorded since the start, including ones dropped from the front.
    total: usize,
    /// Columns still kept. The first one is step `total - kept`.
    kept: usize,
    /// Width of one column on screen, in points.
    column_width: f32,
    /// The column at the left edge of the plot; fractional while panning.
    left: f32,
    /// Whether the newest column stays in view as steps arrive.
    follow: bool,
    command: Option<ViewCommand>,
    /// Steps the two markers sit on: A is placed first, then B.
    markers: [Option<usize>; 2],
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            traces: Vec::new(),
            total: 0,
            kept: 0,
            column_width: DEFAULT_COLUMN_WIDTH,
            left: 0.0,
            follow: true,
            command: None,
            markers: [None; 2],
        }
    }
}

/// The level of a signal now, or `None` if the part or pin doesn't exist.
/// A lamp has no output pins; its signal is whether it is lit.
pub fn signal_level(circuit: &Circuit, pin: OutputPin) -> Option<bool> {
    let c = circuit.component(pin.component)?;
    match c.kind {
        ComponentKind::Lamp => (pin.index == 0).then(|| c.value()),
        kind => (pin.index < kind.output_count()).then(|| c.output(pin.index)),
    }
}

/// A name for a signal. Switches, clocks and lamps use their own name; other
/// parts are numbered by kind in the order they were placed.
pub fn signal_name(circuit: &Circuit, pin: OutputPin) -> Option<String> {
    signal_level(circuit, pin)?;
    let c = circuit.component(pin.component)?;
    let base = if c.label.is_empty() {
        let rank = circuit
            .components()
            .iter()
            .filter(|o| o.kind == c.kind)
            .position(|o| o.id == c.id)
            .unwrap_or(0);
        format!("{} {}", c.kind.name(), rank + 1)
    } else {
        c.label.clone()
    };
    Some(if c.kind.is_flip_flop() {
        let q = if pin.index == ComponentKind::DFF_QN {
            "Q'"
        } else {
            "Q"
        };
        format!("{base} {q}")
    } else {
        base
    })
}

/// Every signal that can be picked, in circuit order.
pub fn candidates(circuit: &Circuit) -> Vec<OutputPin> {
    let mut pins = Vec::new();
    for c in circuit.components() {
        if matches!(c.kind, ComponentKind::High | ComponentKind::Low) {
            continue;
        }
        for index in 0..c.kind.output_count().max(1) {
            pins.push(OutputPin {
                component: c.id,
                index,
            });
        }
    }
    pins
}

impl Timing {
    pub fn new() -> Self {
        Self::default()
    }

    /// The picked signals, top row first.
    pub fn signals(&self) -> Vec<OutputPin> {
        self.traces.iter().map(|t| t.pin).collect()
    }

    pub fn contains(&self, pin: OutputPin) -> bool {
        self.traces.iter().any(|t| t.pin == pin)
    }

    /// Steps recorded so far, counting the starting state as step 0.
    pub fn steps(&self) -> usize {
        self.total.saturating_sub(1)
    }

    /// The step at the left edge of the diagram.
    pub fn first_visible_step(&self) -> f32 {
        (self.total - self.kept) as f32 + self.left
    }

    /// Whether the diagram keeps the newest step in view as steps arrive.
    pub fn following(&self) -> bool {
        self.follow
    }

    pub fn column_width(&self) -> f32 {
        self.column_width
    }

    /// The whole recorded diagram, or `None` with no signals picked.
    pub fn snapshot(&self, circuit: &Circuit) -> Option<Snapshot> {
        if self.traces.is_empty() {
            return None;
        }
        Some(Snapshot {
            names: self
                .traces
                .iter()
                .map(|t| signal_name(circuit, t.pin).unwrap_or_default())
                .collect(),
            levels: self.traces.iter().map(|t| t.levels.clone()).collect(),
            first_step: self.total - self.kept,
            markers: self.markers,
        })
    }

    /// The steps the markers A and B sit on, if placed.
    pub fn markers(&self) -> [Option<usize>; 2] {
        self.markers
    }

    /// Clicking a step with no marker places A, then B; a third marker starts over
    /// with A. Clicking a step that has a marker takes it off.
    pub fn click_step(&mut self, step: usize) {
        if let Some(slot) = self.markers.iter_mut().find(|m| **m == Some(step)) {
            *slot = None;
        } else if let Some(slot) = self.markers.iter_mut().find(|m| m.is_none()) {
            *slot = Some(step);
        } else {
            self.markers = [Some(step), None];
        }
    }

    /// The level of a signal at a step, if it was picked by then and is still kept.
    pub fn level_at(&self, pin: OutputPin, step: usize) -> Option<bool> {
        let column = step.checked_sub(self.total - self.kept)?;
        self.traces
            .iter()
            .find(|t| t.pin == pin)?
            .levels
            .get(column)
            .copied()
            .flatten()
    }

    /// What a signal did, one entry per kept column, oldest first.
    pub fn levels(&self, pin: OutputPin) -> Option<&[Option<bool>]> {
        self.traces
            .iter()
            .find(|t| t.pin == pin)
            .map(|t| t.levels.as_slice())
    }

    /// Adds a row for `pin` starting from now. Does nothing if it is there already
    /// or isn't a signal of this circuit.
    pub fn add(&mut self, circuit: &Circuit, pin: OutputPin) {
        if self.contains(pin) {
            return;
        }
        let Some(level) = signal_level(circuit, pin) else {
            return;
        };
        self.start_if_empty();
        let mut levels = vec![None; self.kept];
        *levels.last_mut().unwrap() = Some(level);
        self.traces.push(Trace { pin, levels });
    }

    pub fn remove(&mut self, pin: OutputPin) {
        self.traces.retain(|t| t.pin != pin);
    }

    pub fn toggle(&mut self, circuit: &Circuit, pin: OutputPin) {
        if self.contains(pin) {
            self.remove(pin);
        } else {
            self.add(circuit, pin);
        }
    }

    fn start_if_empty(&mut self) {
        if self.kept == 0 {
            self.total = 1;
            self.kept = 1;
        }
    }

    /// Time moves on by one step: a new column with the levels as they are now.
    /// Call it after the change; the column before it keeps the levels from
    /// the last [`Self::refresh`], which is how things were before the change.
    pub fn step(&mut self, circuit: &Circuit) {
        self.start_if_empty();
        self.total += 1;
        self.kept += 1;
        for t in &mut self.traces {
            let last = *t.levels.last().unwrap();
            t.levels.push(last);
        }
        if self.kept > MAX_COLUMNS {
            let drop = self.kept - MAX_COLUMNS;
            self.kept = MAX_COLUMNS;
            self.left = (self.left - drop as f32).max(0.0);
            let first_step = self.total - self.kept;
            for marker in &mut self.markers {
                if marker.is_some_and(|step| step < first_step) {
                    *marker = None;
                }
            }
            for t in &mut self.traces {
                t.levels.drain(..drop);
            }
        }
        self.refresh(circuit);
    }

    /// Makes the newest column match the circuit now, and drops rows whose
    /// part is gone.
    pub fn refresh(&mut self, circuit: &Circuit) {
        self.traces
            .retain(|t| signal_level(circuit, t.pin).is_some());
        for t in &mut self.traces {
            if let Some(last) = t.levels.last_mut() {
                *last = signal_level(circuit, t.pin);
            }
        }
    }

    /// Forgets the past and starts over from the circuit as it is now,
    /// keeping the picked signals.
    pub fn restart(&mut self, circuit: &Circuit) {
        self.total = 0;
        self.kept = 0;
        self.left = 0.0;
        self.follow = true;
        self.markers = [None; 2];
        let pins = self.signals();
        self.traces.clear();
        for pin in pins {
            self.add(circuit, pin);
        }
    }

    /// Forgets the past and the picked signals, for when the circuit is replaced.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Draws the toolbar and the diagram.
    /// Returns true when the Export PNG button was clicked.
    pub fn ui(&mut self, ui: &mut Ui, circuit: &Circuit) -> bool {
        let mut export = false;
        ui.horizontal_wrapped(|ui| {
            ui.strong("Timing diagram");
            ui.menu_button("Signals", |ui| {
                let pins = candidates(circuit);
                if pins.is_empty() {
                    ui.label("Place a part first");
                }
                for pin in pins {
                    let Some(name) = signal_name(circuit, pin) else {
                        continue;
                    };
                    let mut picked = self.contains(pin);
                    if ui.checkbox(&mut picked, name).changed() {
                        self.toggle(circuit, pin);
                    }
                }
            })
            .response
            .on_hover_text("Pick the signals to draw");
            let clear = ui.add_enabled(self.total > 1, egui::Button::new("Clear"));
            if clear
                .on_hover_text("Start the diagram over from the circuit as it is now")
                .clicked()
            {
                self.restart(circuit);
            }
            ui.label(format!("Step {}", self.steps()));
            ui.separator();
            let view = |ui: &mut Ui, text: &str, tip: &str, enabled: bool| {
                ui.add_enabled(enabled, egui::Button::new(text))
                    .on_hover_text(tip)
                    .clicked()
            };
            if view(ui, "\u{2212}", "Zoom out to see more steps", true) {
                self.command = Some(ViewCommand::ZoomOut);
            }
            if view(ui, "+", "Zoom in", true) {
                self.command = Some(ViewCommand::ZoomIn);
            }
            if view(ui, "Fit", "Zoom so every step fits across", true) {
                self.command = Some(ViewCommand::Fit);
            }
            if view(
                ui,
                "Latest",
                "Jump to the newest step and follow it",
                !self.follow,
            ) {
                self.command = Some(ViewCommand::Latest);
            }
            let markers = ui.add_enabled(
                self.markers.iter().any(Option::is_some),
                egui::Button::new("Clear markers"),
            );
            if markers.clicked() {
                self.markers = [None; 2];
            }
            let png = ui.add_enabled(
                !self.traces.is_empty(),
                egui::Button::new("Export PNG\u{2026}"),
            );
            if png
                .on_hover_text("Save the whole diagram as a picture for a report")
                .clicked()
            {
                export = true;
            }
            ui.weak("Click: marker \u{b7} Drag or scroll: look back \u{b7} Ctrl+scroll: zoom");
        });
        self.readout(ui, circuit);
        if self.traces.is_empty() {
            ui.label(
                "Pick signals with Signals above, or right-click a part and choose \
                 Show in timing diagram.",
            );
            return export;
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, true])
            .scroll_source(egui::scroll_area::ScrollSource {
                drag: egui::scroll_area::DragScroll::Never,
                ..Default::default()
            })
            .show(ui, |ui| self.diagram(ui, circuit));
        export
    }

    /// The markers' steps, the signals' levels there and the distance between them.
    fn readout(&self, ui: &mut Ui, circuit: &Circuit) {
        let [a, b] = self.markers;
        if a.is_none() && b.is_none() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for (i, step) in self.markers.iter().enumerate() {
                let Some(step) = *step else {
                    continue;
                };
                let levels: Vec<String> = self
                    .traces
                    .iter()
                    .map(|t| {
                        let name = signal_name(circuit, t.pin).unwrap_or_default();
                        format!("{name}={}", level_text(self.level_at(t.pin, step)))
                    })
                    .collect();
                let text = format!("{} at step {step}: {}", MARKER_NAMES[i], levels.join(", "));
                ui.colored_label(MARKER_COLORS[i], text);
            }
            match (a, b) {
                (Some(a), Some(b)) => {
                    let apart = a.abs_diff(b);
                    let unit = if apart == 1 { "step" } else { "steps" };
                    ui.strong(format!("{apart} {unit} apart"));
                }
                _ => {
                    ui.weak("Click again for a second marker");
                }
            }
        });
    }

    /// Keeps the pointed-at column where it is while the column width changes.
    fn zoom(&mut self, factor: f32, anchor: f32) {
        let width = (self.column_width * factor).clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH);
        let column = self.left + anchor / self.column_width;
        self.column_width = width;
        self.left = column - anchor / width;
    }

    fn diagram(&mut self, ui: &mut Ui, circuit: &Circuit) {
        let size = vec2(
            ui.available_width(),
            AXIS_HEIGHT + self.traces.len() as f32 * ROW_HEIGHT,
        );
        let (response, painter) = ui.allocate_painter(size, Sense::click_and_drag());
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, "Timing diagram"));
        let rect = response.rect;
        let plot_left = rect.left() + LABEL_WIDTH;
        let plot_width = (rect.right() - plot_left - 8.0).max(MIN_COLUMN_WIDTH);
        let top = rect.top() + AXIS_HEIGHT;
        let bottom = rect.bottom();
        let kept = self.kept as f32;

        match self.command.take() {
            Some(ViewCommand::ZoomIn) => self.zoom(ZOOM_STEP, plot_width / 2.0),
            Some(ViewCommand::ZoomOut) => self.zoom(1.0 / ZOOM_STEP, plot_width / 2.0),
            Some(ViewCommand::Fit) => {
                self.column_width = (plot_width / kept).clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH);
                self.follow = true;
            }
            Some(ViewCommand::Latest) => self.follow = true,
            None => {}
        }

        // The wheel and pinch go to the diagram while the pointer is over it, so
        // the rows' scroll bar doesn't also move.
        if response.hovered() {
            let pointer_x = response
                .hover_pos()
                .map_or(plot_width / 2.0, |p| p.x - plot_left);
            let (scroll, zoom) = ui.input_mut(|i| {
                let scroll = std::mem::take(&mut i.smooth_scroll_delta);
                (scroll, i.zoom_delta())
            });
            if zoom != 1.0 {
                self.zoom(zoom, pointer_x.clamp(0.0, plot_width));
            }
            let along = scroll.x + scroll.y;
            if along != 0.0 {
                self.left -= along / self.column_width;
                self.follow = false;
            }
        }
        if response.dragged() {
            self.left -= response.drag_delta().x / self.column_width;
            self.follow = false;
        }

        let visible = plot_width / self.column_width;
        let max_left = (kept - visible).max(0.0);
        if self.follow {
            self.left = max_left;
        }
        self.left = self.left.clamp(0.0, max_left);
        self.follow = self.left >= max_left - 1e-3;

        let width = self.column_width;
        let left = self.left;
        if response.clicked()
            && let Some(p) = response.interact_pointer_pos()
            && p.x >= plot_left
            && p.x <= plot_left + plot_width
        {
            let column = (left + (p.x - plot_left) / width).floor();
            if column >= 0.0 && (column as usize) < self.kept {
                self.click_step(self.total - self.kept + column as usize);
            }
        }
        let x = |column: usize| plot_left + (column as f32 - left) * width;
        let first_shown = left.floor() as usize;
        let end_shown = ((left + visible).ceil() as usize + 1).min(self.kept);
        let first_step = self.total - self.kept;

        let visuals = ui.visuals();
        let ink = visuals.text_color();
        let faint = visuals.widgets.noninteractive.bg_stroke.color;
        let panel = visuals.extreme_bg_color;
        let plot_clip = Rect::from_min_max(
            Pos2::new(plot_left, rect.top()),
            Pos2::new(plot_left + plot_width + 4.0, bottom),
        );
        let plot = painter.with_clip_rect(plot_clip);

        let label_every = nice_interval(36.0 / width);
        for column in first_shown..=end_shown.min(self.kept) {
            let step = first_step + column;
            let labelled = step.is_multiple_of(label_every);
            if width >= 8.0 || labelled {
                let strength = if labelled { 1.0 } else { 0.4 };
                plot.vline(
                    x(column),
                    top..=bottom,
                    Stroke::new(1.0, faint.gamma_multiply(strength)),
                );
            }
            if labelled && column < self.kept {
                plot.text(
                    Pos2::new(x(column) + width / 2.0, rect.top() + AXIS_HEIGHT / 2.0),
                    Align2::CENTER_CENTER,
                    step.to_string(),
                    FontId::proportional(11.0),
                    ink.gamma_multiply(0.7),
                );
            }
        }

        let marker_columns: Vec<(usize, usize)> = self
            .markers
            .iter()
            .enumerate()
            .filter_map(|(i, m)| Some((i, (*m)?.checked_sub(first_step)?)))
            .filter(|&(_, column)| column < self.kept)
            .collect();
        for &(i, column) in &marker_columns {
            let color = MARKER_COLORS[i];
            let band = Rect::from_min_max(
                Pos2::new(x(column), top),
                Pos2::new(x(column + 1).max(x(column) + 1.0), bottom),
            );
            plot.rect_filled(band, 0.0, color.gamma_multiply(0.18));
            plot.vline(x(column), top..=bottom, Stroke::new(2.0, color));
        }

        let mut remove = None;
        for (row, trace) in self.traces.iter().enumerate() {
            let y0 = top + row as f32 * ROW_HEIGHT;
            let high_y = y0 + 8.0;
            let low_y = y0 + ROW_HEIGHT - 8.0;
            painter.hline(
                rect.left()..=(plot_left + plot_width),
                y0 + ROW_HEIGHT,
                Stroke::new(1.0, faint.gamma_multiply(0.4)),
            );

            let name = signal_name(circuit, trace.pin).unwrap_or_default();
            let label_clip = Rect::from_min_max(
                Pos2::new(rect.left(), y0),
                Pos2::new(plot_left - REMOVE_SIZE - 6.0, y0 + ROW_HEIGHT),
            );
            painter.with_clip_rect(label_clip).text(
                Pos2::new(rect.left() + 4.0, y0 + ROW_HEIGHT / 2.0),
                Align2::LEFT_CENTER,
                name.as_str(),
                FontId::proportional(14.0),
                ink,
            );
            let button = Rect::from_center_size(
                Pos2::new(plot_left - REMOVE_SIZE / 2.0 - 4.0, y0 + ROW_HEIGHT / 2.0),
                vec2(REMOVE_SIZE, REMOVE_SIZE),
            );
            let button = ui
                .put(button, egui::Button::new("\u{d7}").small())
                .on_hover_text(format!("Remove {name} from the diagram"));
            if button.clicked() {
                remove = Some(trace.pin);
            }

            let y = |level: bool| if level { high_y } else { low_y };
            let stroke = Stroke::new(2.0, ink);
            let mut previous = first_shown
                .checked_sub(1)
                .and_then(|column| trace.levels[column]);
            for (i, &level) in trace.levels[first_shown..end_shown].iter().enumerate() {
                let column = first_shown + i;
                if let Some(level) = level {
                    let (a, b) = (x(column), x(column + 1));
                    if let Some(before) = previous
                        && before != level
                    {
                        plot.line_segment(
                            [Pos2::new(a, y(before)), Pos2::new(a, y(level))],
                            stroke,
                        );
                    }
                    plot.line_segment([Pos2::new(a, y(level)), Pos2::new(b, y(level))], stroke);
                }
                previous = level;
            }
        }
        for &(i, column) in &marker_columns {
            let color = MARKER_COLORS[i];
            let step = first_step + column;
            // Outward from the other marker, so two close markers don't cover each other.
            let leftmost = self.markers.iter().flatten().any(|&other| other > step);
            let (edge, align) = if leftmost {
                (x(column) - 3.0, Align2::RIGHT_CENTER)
            } else {
                (
                    x(column + 1).max(x(column) + 1.0) + 3.0,
                    Align2::LEFT_CENTER,
                )
            };
            badge(
                &plot,
                Pos2::new(edge, rect.top() + AXIS_HEIGHT / 2.0),
                align,
                format!("{} {step}", MARKER_NAMES[i]),
                color,
                panel,
            );
            for (row, trace) in self.traces.iter().enumerate() {
                let level = trace.levels[column];
                badge(
                    &plot,
                    Pos2::new(edge, top + row as f32 * ROW_HEIGHT + ROW_HEIGHT / 2.0),
                    align,
                    level_text(level).to_owned(),
                    color,
                    panel,
                );
            }
        }
        if let Some(pin) = remove {
            self.remove(pin);
        }
    }
}

fn level_text(level: Option<bool>) -> &'static str {
    match level {
        Some(true) => "1",
        Some(false) => "0",
        None => "\u{2013}",
    }
}

/// Small text on a filled, outlined plate so it reads over the waveforms.
fn badge(painter: &Painter, at: Pos2, align: Align2, text: String, color: Color32, fill: Color32) {
    let galley = painter.layout_no_wrap(text, FontId::proportional(12.0), color);
    let rect = align.anchor_size(at, galley.size());
    painter.rect(
        rect.expand2(vec2(3.0, 1.0)),
        3.0,
        fill,
        Stroke::new(1.0, color),
        StrokeKind::Inside,
    );
    painter.galley(rect.min, galley, color);
}

/// The smallest of 1, 2, 5, 10, 20, 50, … that is at least `at_least`.
fn nice_interval(at_least: f32) -> usize {
    let mut base = 1;
    loop {
        for m in [1, 2, 5] {
            if (base * m) as f32 >= at_least {
                return base * m;
            }
        }
        base *= 10;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn old_columns_are_dropped_but_step_numbers_keep_counting() {
        let mut circuit = Circuit::new();
        let a = circuit.add(ComponentKind::Switch, pos2(0.0, 0.0));
        let pin = OutputPin {
            component: a,
            index: 0,
        };
        let mut timing = Timing::new();
        timing.add(&circuit, pin);
        for i in 0..MAX_COLUMNS + 10 {
            circuit.set_switch(a, i % 2 == 0);
            timing.step(&circuit);
        }
        let levels = timing.levels(pin).unwrap();
        assert_eq!(levels.len(), MAX_COLUMNS);
        assert_eq!(timing.steps(), MAX_COLUMNS + 10);
        assert_eq!(
            levels.last().unwrap(),
            &Some((MAX_COLUMNS + 9).is_multiple_of(2))
        );
    }
}
