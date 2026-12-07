//! The timing diagram: the levels of the signals you pick, one row each, one
//! column per step.
//!
//! A step is one change you make or the clock makes: an edge of the running
//! clocks, a click that steps a clock, or a click that flips a switch. Edits
//! to the wiring and undo are not steps; they only correct the newest column,
//! which always shows the circuit as it is now.

use egui::{Align2, FontId, Pos2, Rect, Sense, Stroke, Ui, vec2};

use crate::circuit::{Circuit, ComponentKind, OutputPin};

/// Columns kept; older ones are dropped as new ones arrive.
const MAX_COLUMNS: usize = 2000;

const COLUMN_WIDTH: f32 = 26.0;
const ROW_HEIGHT: f32 = 34.0;
const AXIS_HEIGHT: f32 = 18.0;
const LABEL_WIDTH: f32 = 150.0;
const REMOVE_SIZE: f32 = 18.0;

struct Trace {
    pin: OutputPin,
    /// One entry per column; `None` before the signal was picked.
    levels: Vec<Option<bool>>,
}

#[derive(Default)]
pub struct Timing {
    traces: Vec<Trace>,
    /// Columns recorded since the start, including ones dropped from the front.
    total: usize,
    /// Columns still kept. The first one is step `total - kept`.
    kept: usize,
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
    pub fn ui(&mut self, ui: &mut Ui, circuit: &Circuit) {
        ui.horizontal(|ui| {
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
        });
        if self.traces.is_empty() {
            ui.label(
                "Pick signals with Signals above, or right-click a part and choose \
                 Show in timing diagram.",
            );
            return;
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, true])
            .show(ui, |ui| self.diagram(ui, circuit));
    }

    fn diagram(&mut self, ui: &mut Ui, circuit: &Circuit) {
        let size = vec2(
            ui.available_width(),
            AXIS_HEIGHT + self.traces.len() as f32 * ROW_HEIGHT,
        );
        let (response, painter) = ui.allocate_painter(size, Sense::hover());
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, "Timing diagram"));
        let rect = response.rect;
        let visuals = ui.visuals();
        let ink = visuals.text_color();
        let faint = visuals.widgets.noninteractive.bg_stroke.color;

        let plot_left = rect.left() + LABEL_WIDTH;
        let plot_width = (rect.right() - plot_left - 8.0).max(COLUMN_WIDTH);
        let shown = self.kept.min((plot_width / COLUMN_WIDTH) as usize).max(1);
        let first_shown = self.kept - shown.min(self.kept);
        let first_step = self.total - self.kept;
        let x = |column: usize| plot_left + (column - first_shown) as f32 * COLUMN_WIDTH;
        let plot_right = x(self.kept);
        let top = rect.top() + AXIS_HEIGHT;
        let bottom = rect.bottom();

        let label_every = (36.0 / COLUMN_WIDTH).ceil() as usize;
        for column in first_shown..self.kept {
            let step = first_step + column;
            let labelled = step.is_multiple_of(label_every);
            let line = if labelled {
                Stroke::new(1.0, faint)
            } else {
                Stroke::new(1.0, faint.gamma_multiply(0.4))
            };
            painter.vline(x(column), top..=bottom, line);
            if labelled {
                painter.text(
                    Pos2::new(
                        x(column) + COLUMN_WIDTH / 2.0,
                        rect.top() + AXIS_HEIGHT / 2.0,
                    ),
                    Align2::CENTER_CENTER,
                    step.to_string(),
                    FontId::proportional(11.0),
                    ink.gamma_multiply(0.7),
                );
            }
        }
        painter.vline(plot_right, top..=bottom, Stroke::new(1.0, faint));

        let mut remove = None;
        for (row, trace) in self.traces.iter().enumerate() {
            let y0 = top + row as f32 * ROW_HEIGHT;
            let high_y = y0 + 8.0;
            let low_y = y0 + ROW_HEIGHT - 8.0;
            painter.hline(
                rect.left()..=plot_right,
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
            let mut previous: Option<bool> = None;
            for (i, &level) in trace.levels[first_shown..].iter().enumerate() {
                let column = first_shown + i;
                if let Some(level) = level {
                    let (a, b) = (x(column), x(column + 1));
                    if let Some(before) = previous
                        && before != level
                    {
                        painter.line_segment(
                            [Pos2::new(a, y(before)), Pos2::new(a, y(level))],
                            stroke,
                        );
                    }
                    painter.line_segment([Pos2::new(a, y(level)), Pos2::new(b, y(level))], stroke);
                }
                previous = level;
            }
        }
        if let Some(pin) = remove {
            self.remove(pin);
        }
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
