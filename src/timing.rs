//! The timing diagram: the levels of the signals you pick, one row each, one
//! column per step.
//!
//! A step is one change you make or the clock makes: an edge of the running
//! clocks, a click that steps a clock, a click that flips a switch, or an edit
//! that changes the wiring. Undo or redo that leaves the wiring as it is, and
//! moving parts, are not steps; they only correct the newest column, which
//! always shows the circuit as it is now.

use std::sync::Arc;

use egui::containers::menu::{MenuButton, MenuConfig};
use egui::{
    Align2, Color32, FontId, Painter, PopupCloseBehavior, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui, vec2,
};

use crate::circuit::{Circuit, ComponentId, ComponentKind, InputPin, OutputPin};
use crate::draw;
use crate::explain::{Explanation, describe_edit, explain, lost_chip_pins};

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
const FORMAT_WIDTH: f32 = 34.0;
const MARKER_COLORS: [Color32; 2] = [
    Color32::from_rgb(255, 170, 60),
    Color32::from_rgb(110, 170, 255),
];
/// The mark on a step that was a wiring edit.
const EDIT_COLOR: Color32 = Color32::from_rgb(210, 130, 255);
const MARKER_NAMES: [&str; 2] = ["A", "B"];

/// Most signals one bus can combine.
pub const MAX_BUS_BITS: usize = 16;

/// What a row shows.
#[derive(Clone, PartialEq, Eq)]
enum Source {
    Signal(OutputPin),
    /// Signals read as the bits of a number, the top bit first.
    Bus(Vec<OutputPin>),
}

impl Source {
    /// The row's value now: 0 or 1 for a signal, the number for a bus. `None`
    /// if a part it reads is gone.
    fn value(&self, circuit: &Circuit) -> Option<u32> {
        match self {
            Source::Signal(pin) => signal_level(circuit, *pin).map(u32::from),
            Source::Bus(bits) => bits.iter().try_fold(0, |value, pin| {
                Some(value << 1 | u32::from(signal_level(circuit, *pin)?))
            }),
        }
    }

    /// The signals the row reads, top bit first.
    fn pins(&self) -> Vec<OutputPin> {
        match self {
            Source::Signal(pin) => vec![*pin],
            Source::Bus(bits) => bits.clone(),
        }
    }

    fn pins_mut(&mut self) -> &mut [OutputPin] {
        match self {
            Source::Signal(pin) => std::slice::from_mut(pin),
            Source::Bus(bits) => bits,
        }
    }

    fn name(&self, circuit: &Circuit) -> Option<String> {
        match self {
            Source::Signal(pin) => signal_name(circuit, *pin),
            Source::Bus(bits) => {
                let names: Option<Vec<_>> = bits.iter().map(|p| signal_name(circuit, *p)).collect();
                Some(names?.join(" "))
            }
        }
    }

    /// 1 for a signal, the number of bits for a bus.
    fn bits(&self) -> usize {
        match self {
            Source::Signal(_) => 1,
            Source::Bus(bits) => bits.len(),
        }
    }
}

/// How a bus's number is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BusFormat {
    #[default]
    Decimal,
    /// Base 2 with a digit for every bit, so 1 on three bits is `001`.
    Binary,
    /// Base 16 in capitals with a digit for every four bits (the last group may
    /// be shorter), so 3 on sixteen bits is `0003`.
    Hex,
}

impl BusFormat {
    /// The format after this one when the row's button is clicked.
    pub fn next(self) -> Self {
        match self {
            BusFormat::Decimal => BusFormat::Binary,
            BusFormat::Binary => BusFormat::Hex,
            BusFormat::Hex => BusFormat::Decimal,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            BusFormat::Decimal => "decimal",
            BusFormat::Binary => "binary",
            BusFormat::Hex => "hexadecimal",
        }
    }

    fn short_name(self) -> &'static str {
        match self {
            BusFormat::Decimal => "dec",
            BusFormat::Binary => "bin",
            BusFormat::Hex => "hex",
        }
    }
}

struct Trace {
    source: Source,
    format: BusFormat,
    /// One entry per column; `None` before the row was added.
    values: Vec<Option<u32>>,
    /// For each pin of `source` that is an output of a chip, the lamp inside
    /// the chip that it is. Pin numbers change when a chip is edited; this
    /// is what keeps the row on the signal it was picked for.
    anchors: Vec<Option<ComponentId>>,
    /// The row's name when it last had one, for showing it after its pin is gone.
    last_name: String,
    /// Whether a chip pin of the row has been deleted from its chip. The row
    /// keeps its past and shows nothing from then on.
    removed: bool,
}

impl Trace {
    fn new(circuit: &Circuit, source: Source, format: BusFormat, values: Vec<Option<u32>>) -> Self {
        Self {
            anchors: source
                .pins()
                .iter()
                .map(|p| anchor_of(circuit, *p))
                .collect(),
            last_name: source.name(circuit).unwrap_or_default(),
            removed: false,
            source,
            format,
            values,
        }
    }

    /// What the row is called: its name, and that it was removed if it was.
    fn label(&self, circuit: &Circuit) -> String {
        if self.removed {
            return format!("{} (removed)", self.last_name);
        }
        self.source
            .name(circuit)
            .unwrap_or_else(|| self.last_name.clone())
    }

    fn is_signal(&self, pin: OutputPin) -> bool {
        !self.removed && self.source == Source::Signal(pin)
    }

    /// The row's pins as numbered in `frame`, a circuit from before the chips
    /// were last edited, if they were there.
    fn pins_in(&self, frame: &Circuit) -> Vec<OutputPin> {
        self.source
            .pins()
            .into_iter()
            .zip(&self.anchors)
            .filter_map(|(pin, anchor)| pin_in(frame, pin, *anchor))
            .collect()
    }
}

/// The lamp inside a chip that its output pin `pin` is, if it is a chip's.
fn anchor_of(circuit: &Circuit, pin: OutputPin) -> Option<ComponentId> {
    circuit.component(pin.component)?.output_anchor(pin.index)
}

/// Where the output `pin` is numbered in `circuit` if it was the pin behind
/// `anchor`. Pins that aren't a chip's keep their number.
fn pin_in(circuit: &Circuit, pin: OutputPin, anchor: Option<ComponentId>) -> Option<OutputPin> {
    let Some(anchor) = anchor else {
        return Some(pin);
    };
    Some(OutputPin {
        component: pin.component,
        index: circuit.component(pin.component)?.output_index_of(anchor)?,
    })
}

/// The explanation of a signal at one step, with the flip-flop edge behind it.
pub struct WhyItem {
    pub explanation: Explanation,
    /// When the clock edge that set a flip-flop's bit came, in words.
    pub edge_note: Option<String>,
}

/// What the "why" panel shows: a signal at a step, and the signals followed
/// back from it.
pub struct Why {
    pub step: usize,
    /// The row's name, then each signal followed back from it.
    pub trail: Vec<String>,
    /// What the last signal on the trail did: one item, or one per bit for a bus row
    /// that hasn't been followed back yet.
    pub items: Vec<WhyItem>,
    /// The row's value at the step, as text.
    pub value: String,
    /// What the step was, if it was a wiring edit.
    pub edit: Option<String>,
}

/// The step being explained, and the signals followed back from the row.
struct Inspection {
    source: Source,
    step: usize,
    trail: Vec<OutputPin>,
}

/// One row of the picture.
pub struct SnapshotRow {
    pub name: String,
    /// 1 for a signal, more for a bus.
    pub bits: usize,
    /// How to write a bus's number.
    pub format: BusFormat,
    /// The value in every kept column, oldest first.
    pub values: Vec<Option<u32>>,
}

/// Everything the picture needs, copied out of a [`Timing`].
pub struct Snapshot {
    /// Top row first.
    pub rows: Vec<SnapshotRow>,
    /// The step of the first column.
    pub first_step: usize,
    pub markers: [Option<usize>; 2],
    /// One entry per kept column, oldest first: what the wiring edit that made
    /// the column did, or `None` for any other step.
    pub edits: Vec<Option<String>>,
}

/// Which part of the diagram an Export PNG button saves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportRange {
    Whole,
    /// The steps from marker A to marker B.
    BetweenMarkers,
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
    /// Signals ticked in the bus menu so far, top bit first.
    bus_draft: Vec<OutputPin>,
    /// The circuit as it was at each kept column, which is what the explanations
    /// are worked out from.
    frames: Vec<Arc<Circuit>>,
    /// Like `frames`: what the wiring edit that made each column did, for
    /// columns that are one.
    edits: Vec<Option<Arc<str>>>,
    inspected: Option<Inspection>,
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
            bus_draft: Vec::new(),
            frames: Vec::new(),
            edits: Vec::new(),
            inspected: None,
        }
    }
}

/// Draws one explanation, then the one behind it for a lamp. Returns the
/// signal whose button was clicked, if any.
fn explanation_ui(ui: &mut Ui, e: &Explanation) -> Option<OutputPin> {
    let mut clicked = None;
    ui.label(&e.reason);
    if !e.inputs.is_empty() {
        ui.label(format!("{}:", e.inputs_title));
        for input in &e.inputs {
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                match input.from_pin {
                    Some(pin) => {
                        if ui
                            .button(input.text())
                            .on_hover_text("Follow this input back to the signal that drives it")
                            .clicked()
                        {
                            clicked = Some(pin);
                        }
                    }
                    None => {
                        ui.colored_label(draw::EMPTY_PIN, input.text())
                            .on_hover_text("Marked with a ring on the canvas");
                    }
                }
            });
        }
    }
    if let Some(driver) = &e.driver {
        clicked = clicked.or(explanation_ui(ui, driver));
    }
    clicked
}

/// The level of a signal now, or `None` if the part or pin doesn't exist.
/// A lamp has no output pins; its signal is whether it is lit.
pub fn signal_level(circuit: &Circuit, pin: OutputPin) -> Option<bool> {
    let c = circuit.component(pin.component)?;
    match c.kind {
        ComponentKind::Lamp => (pin.index == 0).then(|| c.value()),
        _ => (pin.index < c.output_count()).then(|| c.output(pin.index)),
    }
}

/// A name for a part: its own name, or its kind numbered in the order placed.
pub fn part_name(circuit: &Circuit, id: ComponentId) -> Option<String> {
    let c = circuit.component(id)?;
    Some(if c.label.is_empty() {
        let rank = circuit
            .components()
            .iter()
            .filter(|o| o.kind == c.kind)
            .position(|o| o.id == c.id)
            .unwrap_or(0);
        format!("{} {}", c.kind.name(), rank + 1)
    } else {
        c.label.clone()
    })
}

/// A name for a signal. Switches, clocks and lamps use their own name; other
/// parts are numbered by kind in the order they were placed.
pub fn signal_name(circuit: &Circuit, pin: OutputPin) -> Option<String> {
    signal_level(circuit, pin)?;
    let c = circuit.component(pin.component)?;
    let base = part_name(circuit, c.id)?;
    Some(if c.kind.is_flip_flop() {
        let q = if pin.index == ComponentKind::DFF_QN {
            "Q'"
        } else {
            "Q"
        };
        format!("{base} {q}")
    } else if let Some(name) = c
        .chip()
        .and_then(|d| d.output_names().get(pin.index).copied())
    {
        format!("{base} {name}")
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
        for index in 0..c.output_count().max(1) {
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

    /// The picked signals, top row first. Buses are not included.
    pub fn signals(&self) -> Vec<OutputPin> {
        self.traces
            .iter()
            .filter_map(|t| match t.source {
                Source::Signal(pin) if !t.removed => Some(pin),
                _ => None,
            })
            .collect()
    }

    /// The buses, top row first, each as its bits from the top bit down.
    pub fn buses(&self) -> Vec<Vec<OutputPin>> {
        self.traces
            .iter()
            .filter_map(|t| match &t.source {
                Source::Bus(bits) => Some(bits.clone()),
                Source::Signal(_) => None,
            })
            .collect()
    }

    /// Rows in the diagram, signals and buses.
    pub fn rows(&self) -> usize {
        self.traces.len()
    }

    pub fn contains(&self, pin: OutputPin) -> bool {
        self.traces.iter().any(|t| t.is_signal(pin))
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
        self.snapshot_columns(circuit, 0..self.kept)
    }

    /// The diagram from marker A to marker B, both steps included, keeping
    /// their step numbers; `None` unless both markers are placed (and signals
    /// are picked).
    pub fn snapshot_between_markers(&self, circuit: &Circuit) -> Option<Snapshot> {
        let [Some(a), Some(b)] = self.markers else {
            return None;
        };
        let first_step = self.total - self.kept;
        let (from, to) = (a.min(b).checked_sub(first_step)?, a.max(b) - first_step);
        self.snapshot_columns(circuit, from..to + 1)
    }

    fn snapshot_columns(
        &self,
        circuit: &Circuit,
        columns: std::ops::Range<usize>,
    ) -> Option<Snapshot> {
        if self.traces.is_empty() || columns.is_empty() || columns.end > self.kept {
            return None;
        }
        Some(Snapshot {
            rows: self
                .traces
                .iter()
                .map(|t| SnapshotRow {
                    name: t.label(circuit),
                    bits: t.source.bits(),
                    format: t.format,
                    values: t.values[columns.clone()].to_vec(),
                })
                .collect(),
            first_step: self.total - self.kept + columns.start,
            markers: self.markers,
            edits: self.edits[columns]
                .iter()
                .map(|e| e.as_deref().map(str::to_owned))
                .collect(),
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

    /// Shows why the row at this position (counting from the top) had its
    /// level at `step`. Markers are left alone.
    pub fn inspect(&mut self, row: usize, step: usize) {
        if let Some(t) = self.traces.get(row) {
            self.inspected = Some(Inspection {
                source: t.source.clone(),
                step,
                trail: Vec::new(),
            });
        }
    }

    /// Stops showing an explanation.
    pub fn stop_inspecting(&mut self) {
        self.inspected = None;
    }

    /// The row (counting from the top) and step being explained, if it is still there.
    pub fn inspected(&self) -> Option<(usize, usize)> {
        let i = self.inspected.as_ref()?;
        let row = self.traces.iter().position(|t| t.source == i.source)?;
        self.value_at(row, i.step)?;
        Some((row, i.step))
    }

    /// What the wiring edit that made this step did, in words; `None` if the
    /// step wasn't a wiring edit or is no longer kept.
    pub fn edit_at(&self, step: usize) -> Option<&str> {
        let column = step.checked_sub(self.total - self.kept)?;
        self.edits.get(column)?.as_deref()
    }

    /// Follows an input of the signal being explained back to the signal
    /// wired to it, at the same step.
    pub fn trace_back(&mut self, pin: OutputPin) {
        if let Some(i) = &mut self.inspected {
            i.trail.push(pin);
        }
    }

    /// Goes back to the explanation `depth` signals along the trail: 0 is the row itself.
    pub fn trace_to(&mut self, depth: usize) {
        if let Some(i) = &mut self.inspected {
            i.trail.truncate(depth);
        }
    }

    /// The signals followed back from the row so far.
    pub fn trail(&self) -> &[OutputPin] {
        self.inspected.as_ref().map_or(&[], |i| &i.trail)
    }

    fn frame_at(&self, step: usize) -> Option<&Circuit> {
        let column = step.checked_sub(self.total - self.kept)?;
        self.frames.get(column).map(|f| &**f)
    }

    /// Why `pin` had its level at `step`, from the circuit as it was then.
    pub fn explain_at(&self, pin: OutputPin, step: usize) -> Option<Explanation> {
        explain(self.frame_at(step)?, pin)
    }

    /// Like [`Self::explain_at`] for `pin` as numbered in the circuit at `step`,
    /// followed to another step, where a chip's pins may be numbered differently.
    fn why_item(&self, pin: OutputPin, step: usize) -> Option<WhyItem> {
        let explanation = self.explain_at(pin, step)?;
        let anchor = anchor_of(self.frame_at(step)?, pin);
        let edge_at = |at: usize| {
            let frame = self.frame_at(at)?;
            explain(frame, pin_in(frame, pin, anchor)?)?.edge
        };
        let edge_note = explanation.edge.map(|serial| {
            let mut first = step;
            while first > self.total - self.kept && edge_at(first - 1) == Some(serial) {
                first -= 1;
            }
            if first > self.total - self.kept {
                format!("That clock edge came at step {first}.")
            } else {
                format!("That clock edge came at step {first} or earlier.")
            }
        });
        Some(WhyItem {
            explanation,
            edge_note,
        })
    }

    /// What the panel shows now, or `None` if nothing is being explained.
    pub fn why(&self, circuit: &Circuit) -> Option<Why> {
        let (row, step) = self.inspected()?;
        let i = self.inspected.as_ref()?;
        let trace = &self.traces[row];
        let frame = self.frame_at(step)?;
        let mut trail = vec![trace.label(circuit)];
        trail.extend(
            i.trail
                .iter()
                .map(|p| signal_name(frame, *p).unwrap_or_default()),
        );
        let pins = match i.trail.last() {
            Some(pin) => vec![*pin],
            None => trace.pins_in(frame),
        };
        Some(Why {
            step,
            trail,
            items: pins
                .into_iter()
                .filter_map(|p| self.why_item(p, step))
                .collect(),
            value: value_text(trace.source.bits(), trace.format, self.value_at(row, step)),
            edit: self.edit_at(step).map(str::to_owned),
        })
    }

    /// The input pins shown as empty in the panel that still have no wire, for
    /// the canvas to mark.
    pub fn empty_inputs(&self, circuit: &Circuit) -> Vec<InputPin> {
        let Some(why) = self.why(circuit) else {
            return Vec::new();
        };
        why.items
            .iter()
            .flat_map(|item| item.explanation.empty_inputs())
            .filter(|pin| {
                circuit
                    .component(pin.component)
                    .is_some_and(|c| pin.index < c.input_count())
                    && circuit.wire_into(*pin).is_none()
            })
            .collect()
    }

    /// The explanation of what is on show as lines of text: the row's signals
    /// at `step`, or the last signal followed back from them.
    pub fn explanation_lines(&self, row: usize, step: usize) -> Option<Vec<String>> {
        self.value_at(row, step)?;
        let trace = self.traces.get(row)?;
        let mut lines = Vec::new();
        for pin in trace.pins_in(self.frame_at(step)?) {
            let item = self.why_item(pin, step)?;
            lines.extend(item.explanation.lines());
            lines.extend(item.edge_note);
        }
        Some(lines)
    }

    /// The level of a signal at a step, if it was picked by then and is still kept.
    pub fn level_at(&self, pin: OutputPin, step: usize) -> Option<bool> {
        let column = step.checked_sub(self.total - self.kept)?;
        self.traces
            .iter()
            .find(|t| t.is_signal(pin))?
            .values
            .get(column)
            .copied()
            .flatten()
            .map(|v| v != 0)
    }

    /// The number a row shows at a step: the level for a signal, the value
    /// of the bits for a bus. `row` counts from the top.
    pub fn value_at(&self, row: usize, step: usize) -> Option<u32> {
        let column = step.checked_sub(self.total - self.kept)?;
        self.traces.get(row)?.values.get(column).copied().flatten()
    }

    /// What a signal did, one entry per kept column, oldest first.
    pub fn levels(&self, pin: OutputPin) -> Option<Vec<Option<bool>>> {
        let trace = self.traces.iter().find(|t| t.is_signal(pin))?;
        Some(trace.values.iter().map(|v| v.map(|v| v != 0)).collect())
    }

    /// What a bus did, one number per kept column, oldest first.
    pub fn bus_values(&self, bits: &[OutputPin]) -> Option<Vec<Option<u32>>> {
        let trace = self.traces.iter().find(|t| match &t.source {
            Source::Bus(b) => b == bits,
            Source::Signal(_) => false,
        })?;
        Some(trace.values.clone())
    }

    /// Adds a row for `pin` starting from now. Does nothing if it is there already
    /// or isn't a signal of this circuit.
    pub fn add(&mut self, circuit: &Circuit, pin: OutputPin) {
        if self.contains(pin) {
            return;
        }
        self.add_source(circuit, Source::Signal(pin), BusFormat::default());
    }

    /// Adds a row that shows `bits` as a number, the first signal being the top
    /// bit. Needs two to [`MAX_BUS_BITS`] signals of this circuit, and does
    /// nothing if the same bus is there already.
    pub fn add_bus(&mut self, circuit: &Circuit, bits: Vec<OutputPin>) {
        if bits.len() >= 2 && bits.len() <= MAX_BUS_BITS {
            self.add_source(circuit, Source::Bus(bits), BusFormat::default());
        }
    }

    fn add_source(&mut self, circuit: &Circuit, source: Source, format: BusFormat) {
        if self.traces.iter().any(|t| t.source == source) {
            return;
        }
        let Some(value) = source.value(circuit) else {
            return;
        };
        self.start_if_empty(circuit);
        let mut values = vec![None; self.kept];
        *values.last_mut().unwrap() = Some(value);
        self.traces
            .push(Trace::new(circuit, source, format, values));
    }

    pub fn remove(&mut self, pin: OutputPin) {
        self.traces.retain(|t| !t.is_signal(pin));
    }

    /// How the bus in this row (counting from the top) is written.
    pub fn bus_format(&self, row: usize) -> Option<BusFormat> {
        self.traces
            .get(row)
            .filter(|t| t.source.bits() > 1)
            .map(|t| t.format)
    }

    /// Chooses how the bus in this row is written. Signals ignore it.
    pub fn set_bus_format(&mut self, row: usize, format: BusFormat) {
        if let Some(t) = self.traces.get_mut(row)
            && t.source.bits() > 1
        {
            t.format = format;
        }
    }

    /// Removes the row at this position, counting from the top.
    pub fn remove_row(&mut self, row: usize) {
        if row < self.traces.len() {
            self.traces.remove(row);
        }
    }

    pub fn toggle(&mut self, circuit: &Circuit, pin: OutputPin) {
        if self.contains(pin) {
            self.remove(pin);
        } else {
            self.add(circuit, pin);
        }
    }

    fn start_if_empty(&mut self, circuit: &Circuit) {
        if self.kept == 0 {
            self.total = 1;
            self.kept = 1;
            self.frames = vec![Arc::new(circuit.clone())];
            self.edits = vec![None];
        }
    }

    /// Time moves on by one step: a new column with the levels as they are now.
    /// Call it after the change; the column before it keeps the levels from
    /// the last [`Self::refresh`], which is how things were before the change.
    pub fn step(&mut self, circuit: &Circuit) {
        self.start_if_empty(circuit);
        self.total += 1;
        self.kept += 1;
        let edit = describe_edit(self.frames.last().unwrap(), circuit);
        self.edits.push(edit.map(Arc::from));
        self.frames.push(self.frames.last().unwrap().clone());
        for t in &mut self.traces {
            let last = *t.values.last().unwrap();
            t.values.push(last);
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
            self.frames.drain(..drop);
            self.edits.drain(..drop);
            for t in &mut self.traces {
                t.values.drain(..drop);
            }
        }
        self.update_newest(circuit);
    }

    /// Makes the newest column match the circuit now, and drops rows whose
    /// part is gone. If the wiring is not what the newest column recorded, the
    /// edit is a step of its own: that column keeps the circuit as it was and
    /// a new one starts with the rewired circuit.
    pub fn refresh(&mut self, circuit: &Circuit) {
        if self.frames.last().is_some_and(|last| {
            last.stable_wires() != circuit.stable_wires()
                || !lost_chip_pins(last, circuit).is_empty()
        }) {
            self.step(circuit);
        } else {
            self.update_newest(circuit);
        }
    }

    /// Keeps each row on the signal it was picked for when the pins of a chip
    /// have changed places, and marks the rows whose pin was deleted.
    fn follow_chip_pins(&mut self, circuit: &Circuit) {
        let inspected = self
            .inspected
            .as_ref()
            .and_then(|i| self.traces.iter().position(|t| t.source == i.source));
        for t in &mut self.traces {
            let mut removed = false;
            for (pin, anchor) in t.source.pins_mut().iter_mut().zip(&t.anchors) {
                let Some(anchor) = anchor else {
                    continue;
                };
                match circuit
                    .component(pin.component)
                    .map(|c| c.output_index_of(*anchor))
                {
                    Some(Some(index)) => pin.index = index,
                    Some(None) => removed = true,
                    None => {}
                }
            }
            t.removed = removed;
        }
        if let (Some(row), Some(i)) = (inspected, self.inspected.as_mut()) {
            i.source = self.traces[row].source.clone();
        }
    }

    fn update_newest(&mut self, circuit: &Circuit) {
        self.follow_chip_pins(circuit);
        self.traces
            .retain(|t| t.removed || t.source.value(circuit).is_some());
        for t in &mut self.traces {
            if let Some(last) = t.values.last_mut() {
                *last = if t.removed {
                    None
                } else {
                    t.source.value(circuit)
                };
            }
            if !t.removed
                && let Some(name) = t.source.name(circuit)
            {
                t.last_name = name;
            }
        }
        if let Some(last) = self.frames.last_mut()
            && !last.same_state(circuit)
        {
            *last = Arc::new(circuit.clone());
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
        self.inspected = None;
        self.frames.clear();
        self.edits.clear();
        let rows: Vec<_> = self
            .traces
            .drain(..)
            .filter(|t| !t.removed)
            .map(|t| (t.source, t.format))
            .collect();
        for (source, format) in rows {
            self.add_source(circuit, source, format);
        }
    }

    /// Forgets the past and the picked signals, for when the circuit is replaced.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Draws the toolbar and the diagram.
    /// Returns which Export PNG button was clicked, if any.
    pub fn ui(&mut self, ui: &mut Ui, circuit: &Circuit) -> Option<ExportRange> {
        let mut export = None;
        ui.horizontal_wrapped(|ui| {
            ui.strong("Timing diagram");
            // Ticking several signals in a row shouldn't close the menu each time.
            let stays_open =
                MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
            let (signals, _) = MenuButton::new("Signals")
                .config(stays_open.clone())
                .ui(ui, |ui| {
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
                });
            signals.on_hover_text("Pick the signals to draw");
            let (bus, _) = MenuButton::new("Add bus")
                .config(stays_open)
                .ui(ui, |ui| self.bus_menu(ui, circuit));
            bus.on_hover_text("Combine signals into one row that shows them as a number");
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
                export = Some(ExportRange::Whole);
            }
            let between = ui.add_enabled(
                !self.traces.is_empty() && self.markers.iter().all(Option::is_some),
                egui::Button::new("Export A-B PNG\u{2026}"),
            );
            if between
                .on_hover_text("Save only the steps from marker A to marker B, with their own step numbers")
                .clicked()
            {
                export = Some(ExportRange::BetweenMarkers);
            }
            ui.weak(
                "Click: marker \u{b7} Right-click: why \u{b7} Drag or scroll: look back \u{b7} Ctrl+scroll: zoom",
            );
        });
        self.readout(ui, circuit);
        self.explanation_panel(ui, circuit);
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

    /// The menu for building a bus: tick the signals from the top bit down.
    fn bus_menu(&mut self, ui: &mut Ui, circuit: &Circuit) {
        self.bus_draft
            .retain(|pin| signal_level(circuit, *pin).is_some());
        ui.label("Tick the signals from the top bit down:");
        let pins = candidates(circuit);
        if pins.is_empty() {
            ui.label("Place a part first");
        }
        for pin in pins {
            let Some(name) = signal_name(circuit, pin) else {
                continue;
            };
            let at = self.bus_draft.iter().position(|p| *p == pin);
            let text = match at {
                Some(i) => format!("{name}  (bit {})", self.bus_draft.len() - i - 1),
                None => name,
            };
            let mut ticked = at.is_some();
            let full = self.bus_draft.len() >= MAX_BUS_BITS;
            if ui
                .add_enabled(ticked || !full, egui::Checkbox::new(&mut ticked, text))
                .changed()
            {
                match at {
                    Some(i) => {
                        self.bus_draft.remove(i);
                    }
                    None => self.bus_draft.push(pin),
                }
            }
        }
        ui.separator();
        let names: Vec<String> = self
            .bus_draft
            .iter()
            .filter_map(|p| signal_name(circuit, *p))
            .collect();
        ui.label(if names.is_empty() {
            "No signals ticked".to_owned()
        } else {
            format!("Bus: {}", names.join(" "))
        });
        let ready = self.bus_draft.len() >= 2;
        let add = ui.add_enabled(ready, egui::Button::new("Add row"));
        if add
            .on_hover_text("The first signal ticked is the top bit")
            .clicked()
        {
            let bits = std::mem::take(&mut self.bus_draft);
            self.add_bus(circuit, bits);
            ui.close();
        }
        if ui.button("Start over").clicked() {
            self.bus_draft.clear();
        }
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
                    .enumerate()
                    .map(|(row, t)| {
                        let name = t.label(circuit);
                        let value = value_text(t.source.bits(), t.format, self.value_at(row, step));
                        format!("{name}={value}")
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

    /// Why the signal asked about had its level at that step, with its inputs
    /// as buttons that follow the signal back to what drives it.
    fn explanation_panel(&mut self, ui: &mut Ui, circuit: &Circuit) {
        let Some(why) = self.why(circuit) else {
            return;
        };
        let mut close = false;
        let mut back_to = None;
        let mut follow = None;
        ui.group(|ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!(
                    "Why {} = {} at step {}",
                    why.trail[0], why.value, why.step
                ));
                close = ui.small_button("\u{d7}").on_hover_text("Close").clicked();
            });
            if let Some(edit) = &why.edit {
                ui.colored_label(EDIT_COLOR, format!("This step was an edit: {edit}."));
            }
            if why.trail.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Followed back:");
                    for (depth, name) in why.trail.iter().enumerate() {
                        if depth > 0 {
                            ui.label(">");
                        }
                        let last = depth + 1 == why.trail.len();
                        if ui
                            .add_enabled(!last, egui::Button::new(name).small())
                            .on_hover_text("Go back to this signal")
                            .clicked()
                        {
                            back_to = Some(depth);
                        }
                    }
                });
            }
            for item in &why.items {
                follow = follow.or(explanation_ui(ui, &item.explanation));
                if let Some(note) = &item.edge_note {
                    ui.label(note);
                }
            }
        });
        if close {
            self.inspected = None;
        } else if let Some(depth) = back_to {
            self.trace_to(depth);
        } else if let Some(pin) = follow {
            self.trace_back(pin);
        }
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
        if response.secondary_clicked()
            && let Some(p) = response.interact_pointer_pos()
            && p.x >= plot_left
            && p.x <= plot_left + plot_width
            && p.y >= top
        {
            let column = (left + (p.x - plot_left) / width).floor();
            let row = ((p.y - top) / ROW_HEIGHT).floor() as usize;
            if column >= 0.0 && (column as usize) < self.kept && row < self.traces.len() {
                self.inspect(row, self.total - self.kept + column as usize);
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

        let shown = self
            .edits
            .iter()
            .enumerate()
            .take(end_shown)
            .skip(first_shown);
        for (column, _) in shown.filter(|(_, edit)| edit.is_some()) {
            let at = x(column);
            plot.vline(
                at,
                top..=bottom,
                Stroke::new(1.0, EDIT_COLOR.gamma_multiply(0.6)),
            );
            let mid = Pos2::new(at, rect.top() + AXIS_HEIGHT - 4.0);
            plot.add(Shape::convex_polygon(
                vec![
                    mid + vec2(0.0, -4.0),
                    mid + vec2(4.0, 0.0),
                    mid + vec2(0.0, 4.0),
                    mid + vec2(-4.0, 0.0),
                ],
                EDIT_COLOR,
                Stroke::NONE,
            ));
        }
        let edit_hover = response.hover_pos().and_then(|p| {
            let in_axis = p.y >= rect.top() && p.y < top;
            let column = ((left + (p.x - plot_left) / width).round()) as isize;
            let near = (p.x - x(column.max(0) as usize)).abs() <= 8.0;
            (in_axis && near && p.x >= plot_left && column >= 0)
                .then(|| self.edits.get(column as usize)?.as_deref())
                .flatten()
                .map(|text| {
                    let step = first_step + column as usize;
                    format!("Step {step}: {text}")
                })
        });
        if let Some(text) = edit_hover {
            response.clone().on_hover_text_at_pointer(text);
        }

        if let Some((row, step)) = self.inspected()
            && let Some(column) = step.checked_sub(first_step)
        {
            let cell = Rect::from_min_max(
                Pos2::new(x(column), top + row as f32 * ROW_HEIGHT),
                Pos2::new(
                    x(column + 1).max(x(column) + 1.0),
                    top + (row + 1) as f32 * ROW_HEIGHT,
                ),
            );
            plot.rect_stroke(cell, 0.0, Stroke::new(2.0, ink), StrokeKind::Inside);
        }

        let mut remove = None;
        let mut flip_format = None;
        for (row, trace) in self.traces.iter().enumerate() {
            let y0 = top + row as f32 * ROW_HEIGHT;
            let high_y = y0 + 8.0;
            let low_y = y0 + ROW_HEIGHT - 8.0;
            painter.hline(
                rect.left()..=(plot_left + plot_width),
                y0 + ROW_HEIGHT,
                Stroke::new(1.0, faint.gamma_multiply(0.4)),
            );

            let name = trace.label(circuit);
            let is_bus = trace.source.bits() > 1;
            let buttons_width = if is_bus {
                REMOVE_SIZE + FORMAT_WIDTH + 8.0
            } else {
                REMOVE_SIZE + 6.0
            };
            let label_clip = Rect::from_min_max(
                Pos2::new(rect.left(), y0),
                Pos2::new(plot_left - buttons_width, y0 + ROW_HEIGHT),
            );
            if trace.removed {
                // The pin is gone from its chip; say so where it can't be clipped away.
                let painter = painter.with_clip_rect(label_clip);
                painter.text(
                    Pos2::new(rect.left() + 4.0, y0 + 11.0),
                    Align2::LEFT_CENTER,
                    trace.last_name.as_str(),
                    FontId::proportional(13.0),
                    faint,
                );
                painter.text(
                    Pos2::new(rect.left() + 4.0, y0 + ROW_HEIGHT - 9.0),
                    Align2::LEFT_CENTER,
                    "removed from its chip",
                    FontId::proportional(11.0),
                    crate::draw::EMPTY_PIN,
                );
            } else {
                painter.with_clip_rect(label_clip).text(
                    Pos2::new(rect.left() + 4.0, y0 + ROW_HEIGHT / 2.0),
                    Align2::LEFT_CENTER,
                    name.as_str(),
                    FontId::proportional(14.0),
                    ink,
                );
            }
            let button = Rect::from_center_size(
                Pos2::new(plot_left - REMOVE_SIZE / 2.0 - 4.0, y0 + ROW_HEIGHT / 2.0),
                vec2(REMOVE_SIZE, REMOVE_SIZE),
            );
            let button = ui
                .put(button, egui::Button::new("\u{d7}").small())
                .on_hover_text(if trace.removed {
                    format!(
                        "{} was deleted from its chip, so nothing is recorded for it from \
                         that step on. Click to remove the row.",
                        trace.last_name
                    )
                } else {
                    format!("Remove {name} from the diagram")
                });
            if button.clicked() {
                remove = Some(row);
            }
            if is_bus {
                let area = Rect::from_center_size(
                    Pos2::new(
                        plot_left - REMOVE_SIZE - 8.0 - FORMAT_WIDTH / 2.0,
                        y0 + ROW_HEIGHT / 2.0,
                    ),
                    vec2(FORMAT_WIDTH, REMOVE_SIZE),
                );
                let text = trace.format.short_name();
                let tip = format!(
                    "Written in {}. Click to write it in {}.",
                    trace.format.name(),
                    trace.format.next().name()
                );
                if ui
                    .put(area, egui::Button::new(text).small())
                    .on_hover_text(tip)
                    .clicked()
                {
                    flip_format = Some(row);
                }
            }

            let stroke = Stroke::new(2.0, ink);
            if trace.source.bits() > 1 {
                for run in runs(&trace.values) {
                    if run.end < first_shown || run.start > end_shown {
                        continue;
                    }
                    let (a, b) = (x(run.start), x(run.end));
                    let slant = (b - a).min(24.0) / 3.0;
                    let mid = (high_y + low_y) / 2.0;
                    plot.add(Shape::closed_line(
                        vec![
                            Pos2::new(a + slant, high_y),
                            Pos2::new(b - slant, high_y),
                            Pos2::new(b, mid),
                            Pos2::new(b - slant, low_y),
                            Pos2::new(a + slant, low_y),
                            Pos2::new(a, mid),
                        ],
                        stroke,
                    ));
                    let text = value_text(trace.source.bits(), trace.format, Some(run.value));
                    let room = (b - a) - 2.0 * slant - 4.0;
                    // The biggest size that fits; binary digits need more room.
                    let galley = [13.0, 11.0, 9.0]
                        .into_iter()
                        .map(|size| plot.layout_no_wrap(text.clone(), FontId::monospace(size), ink))
                        .find(|g| g.size().x <= room);
                    if let Some(galley) = galley {
                        let at = Pos2::new((a + b) / 2.0, mid) - galley.size() / 2.0;
                        plot.rect_filled(
                            Rect::from_min_size(at, galley.size()).expand2(vec2(2.0, 0.0)),
                            0.0,
                            panel,
                        );
                        plot.galley(at, galley, ink);
                    }
                }
                continue;
            }
            let y = |level: bool| if level { high_y } else { low_y };
            let mut previous = first_shown
                .checked_sub(1)
                .and_then(|column| trace.values[column]);
            for (i, &value) in trace.values[first_shown..end_shown].iter().enumerate() {
                let column = first_shown + i;
                if let Some(value) = value {
                    let (a, b) = (x(column), x(column + 1));
                    if let Some(before) = previous
                        && before != value
                    {
                        plot.line_segment(
                            [Pos2::new(a, y(before != 0)), Pos2::new(a, y(value != 0))],
                            stroke,
                        );
                    }
                    plot.line_segment(
                        [Pos2::new(a, y(value != 0)), Pos2::new(b, y(value != 0))],
                        stroke,
                    );
                }
                previous = value;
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
                let value = trace.values[column];
                badge(
                    &plot,
                    Pos2::new(edge, top + row as f32 * ROW_HEIGHT + ROW_HEIGHT / 2.0),
                    align,
                    value_text(trace.source.bits(), trace.format, value),
                    color,
                    panel,
                );
            }
        }
        if let Some(row) = flip_format
            && let Some(format) = self.bus_format(row)
        {
            self.set_bus_format(row, format.next());
        }
        if let Some(row) = remove {
            self.remove_row(row);
        }
    }
}

/// A row's value as text: 0 or 1 for a signal, the number for a bus written
/// as `format` says, a dash where the row wasn't recorded.
pub fn value_text(bits: usize, format: BusFormat, value: Option<u32>) -> String {
    match (bits, format, value) {
        (_, _, None) => "\u{2013}".to_owned(),
        (1, _, Some(v)) => v.to_string(),
        (_, BusFormat::Decimal, Some(v)) => v.to_string(),
        (bits, BusFormat::Binary, Some(v)) => format!("{v:0bits$b}"),
        (bits, BusFormat::Hex, Some(v)) => format!("{v:0digits$X}", digits = bits.div_ceil(4)),
    }
}

/// A stretch of columns where a row holds one value.
pub struct Run {
    pub start: usize,
    /// One past the last column.
    pub end: usize,
    pub value: u32,
}

/// The stretches of equal values, skipping columns before the row existed.
pub fn runs(values: &[Option<u32>]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for (column, value) in values.iter().enumerate() {
        let Some(value) = *value else {
            continue;
        };
        match runs.last_mut() {
            Some(run) if run.end == column && run.value == value => run.end += 1,
            _ => runs.push(Run {
                start: column,
                end: column + 1,
                value,
            }),
        }
    }
    runs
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
