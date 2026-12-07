use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use egui::{
    Color32, CursorIcon, Key, KeyboardShortcut, Modifiers, Painter, PointerButton, Pos2, Rect,
    Sense, Stroke, Ui, Vec2, ViewportCommand,
};
use egui_file_dialog::{DialogState, FileDialog};

use crate::circuit::{
    Circuit, ComponentId, ComponentKind, InputPin, OutputPin, Pin, RenameError, Wire,
};
use crate::draw;
use crate::export;
use crate::file;
use crate::history::History;
use crate::layout::{self, GRID, PIN_HIT_RADIUS};
use crate::route;
use crate::timing::{self, ExportRange, Timing};

const NEW: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::N);
const OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
const SAVE_AS: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::S);
const QUIT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Q);
const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
const REDO_ALT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);
const FILE_FILTER: &str = "Circuits";
const PNG_FILTER: &str = "PNG images";
const MAX_NAME_CHARS: usize = 24;

const WIRE_HIT_DISTANCE: f32 = 5.0;

/// Speeds a clock can run at, in full cycles (a rising and a falling edge) per second.
const CLOCK_HZ: std::ops::RangeInclusive<f32> = 0.25..=10.0;
const DEFAULT_CLOCK_HZ: f32 = 1.0;
/// Most edges one frame applies, so a stalled window doesn't replay a backlog.
const MAX_EDGES_PER_FRAME: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Place(ComponentKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Component(ComponentId),
    /// A wire, identified by the input it drives.
    Wire(InputPin),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Pin(Pin),
    /// The name above a switch, clock or lamp.
    Label(ComponentId),
    /// A clock's run/pause button.
    ClockRun(ComponentId),
    Body(ComponentId),
    Wire(InputPin),
}

/// Actions that throw away the circuit being edited, so they ask about
/// unsaved changes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Discard {
    New,
    Open,
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DialogPurpose {
    Open,
    /// Save, then carry on with the action that asked for the save.
    SaveAs {
        then: Option<Discard>,
    },
    /// Write the timing diagram as a picture.
    ExportPng(ExportRange),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UnsavedChoice {
    Save,
    DontSave,
    Cancel,
}

struct Rename {
    id: ComponentId,
    text: String,
    /// Set until the text box has been shown once and given focus.
    just_started: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    None,
    Moving { id: ComponentId, grab: Vec2 },
    Wiring { from: Pin },
    Panning,
}

pub struct LogicSimApp {
    pub circuit: Circuit,
    pub tool: Tool,
    pub selection: Option<Selection>,
    pub timing: Timing,
    pan: Vec2,
    drag: Drag,
    /// What was under the pointer when the context menu was opened, and where.
    context: Option<(Option<Hit>, Pos2)>,
    canvas_rect: Rect,
    rename: Option<Rename>,

    /// Clocks that are running by themselves. Not saved and not part of undo:
    /// a file opens with every clock stopped.
    running: HashSet<ComponentId>,
    clock_hz: f32,
    /// Time since the last edge of the running clocks, in seconds.
    clock_elapsed: f32,

    path: Option<PathBuf>,
    saved_revision: u64,
    file_dialog: FileDialog,
    dialog_purpose: Option<DialogPurpose>,
    unsaved_prompt: Option<Discard>,
    error: Option<String>,
    shown_title: String,
    quitting: bool,

    history: History,
    /// The change waiting to be recorded in `history` only flipped switches.
    pending_flips: bool,
}

impl Default for LogicSimApp {
    fn default() -> Self {
        Self {
            circuit: Circuit::new(),
            tool: Tool::Select,
            selection: None,
            timing: Timing::new(),
            pan: Vec2::ZERO,
            drag: Drag::None,
            context: None,
            canvas_rect: Rect::NOTHING,
            rename: None,
            running: HashSet::new(),
            clock_hz: DEFAULT_CLOCK_HZ,
            clock_elapsed: 0.0,
            path: None,
            saved_revision: 0,
            file_dialog: FileDialog::new()
                .add_file_filter_extensions(FILE_FILTER, vec!["json"])
                .default_file_filter(FILE_FILTER)
                .add_save_extension(FILE_FILTER, "json")
                .add_save_extension(PNG_FILTER, "png")
                .default_save_extension(FILE_FILTER),
            dialog_purpose: None,
            unsaved_prompt: None,
            error: None,
            shown_title: String::new(),
            quitting: false,
            history: History::new(&Circuit::new()),
            pending_flips: false,
        }
    }
}

impl eframe::App for LogicSimApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

impl LogicSimApp {
    /// Starts with the circuit in `path`. A file that doesn't exist yet gives an
    /// empty canvas that saves to `path`; one that can't be read gives an empty,
    /// untitled canvas and an error message.
    pub fn open_file(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let path = std::path::absolute(&path).unwrap_or(path);
        let mut app = Self::default();
        if path.exists() {
            app.load(path);
        } else {
            app.path = Some(path);
        }
        app
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let dt = ui.input(|i| i.unstable_dt).clamp(0.0, 0.25);
        self.advance_clocks(dt);
        if !self.running.is_empty() {
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }

        self.handle_close_request(ui);
        if !self.modal_open() {
            self.handle_shortcuts(ui);
        }

        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        let export = egui::Panel::bottom("timing")
            .resizable(true)
            .default_size(150.0)
            .show(ui, |ui| self.timing.ui(ui, &self.circuit))
            .inner;
        if let Some(range) = export
            && !self.modal_open()
        {
            self.show_export_dialog(range);
        }
        egui::CentralPanel::no_frame().show(ui, |ui| self.canvas(ui));

        self.file_dialog_ui(ui);
        self.unsaved_prompt_ui(ui);
        self.error_ui(ui);

        self.timing.refresh(&self.circuit);

        if self.drag == Drag::None {
            self.history.record(&self.circuit, self.pending_flips);
            self.pending_flips = false;
        }

        let title = self.title();
        if title != self.shown_title {
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.shown_title = title;
        }
        if self.quitting {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
    }

    pub fn is_running(&self, id: ComponentId) -> bool {
        self.running.contains(&id)
    }

    /// Starts or stops a clock. Anything but a clock is ignored.
    pub fn set_running(&mut self, id: ComponentId, running: bool) {
        let is_clock = self
            .circuit
            .component(id)
            .is_some_and(|c| c.kind == ComponentKind::Clock);
        if running && is_clock {
            if self.running.is_empty() {
                self.clock_elapsed = 0.0;
            }
            self.running.insert(id);
        } else {
            self.running.remove(&id);
        }
    }

    pub fn clock_hz(&self) -> f32 {
        self.clock_hz
    }

    pub fn set_clock_hz(&mut self, hz: f32) {
        self.clock_hz = hz.clamp(*CLOCK_HZ.start(), *CLOCK_HZ.end());
    }

    /// Lets `dt` seconds pass for the running clocks. They all change level
    /// together every half period; each change is one edge.
    pub fn advance_clocks(&mut self, dt: f32) {
        self.running
            .retain(|&id| self.circuit.component(id).is_some());
        if self.running.is_empty() {
            self.clock_elapsed = 0.0;
            return;
        }
        let half_period = 0.5 / self.clock_hz;
        self.clock_elapsed += dt;
        let mut edges = 0;
        while self.clock_elapsed >= half_period {
            self.clock_elapsed -= half_period;
            if edges < MAX_EDGES_PER_FRAME {
                edges += 1;
                // In circuit order, so the result doesn't depend on hashing.
                let ids: Vec<_> = self
                    .circuit
                    .components()
                    .iter()
                    .map(|c| c.id)
                    .filter(|id| self.running.contains(id))
                    .collect();
                for id in ids {
                    self.circuit.tick_clock(id);
                }
                self.timing.step(&self.circuit);
            }
        }
    }

    /// The file being edited, if it has been saved or opened.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.circuit.revision() != self.saved_revision
    }

    pub fn title(&self) -> String {
        let star = if self.has_unsaved_changes() { "*" } else { "" };
        format!("{star}{} \u{2014} Logic Sim", self.file_name())
    }

    /// The message currently shown for a failed open or save.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn file_name(&self) -> String {
        self.path.as_deref().and_then(Path::file_name).map_or_else(
            || "Untitled".to_owned(),
            |n| n.to_string_lossy().into_owned(),
        )
    }

    /// Replaces the circuit with the one in `path`, without asking about
    /// unsaved changes. On failure the current circuit stays and an error is shown.
    pub fn load(&mut self, path: PathBuf) {
        match file::load(&path) {
            Ok(circuit) => {
                self.saved_revision = circuit.revision();
                self.circuit = circuit;
                self.path = Some(path);
                self.reset_view();
                self.history.reset(&self.circuit);
            }
            Err(e) => {
                self.error = Some(format!(
                    "Couldn't open \u{201c}{}\u{201d}: {e}.",
                    path.display()
                ));
            }
        }
    }

    /// Saves to `path` (adding `.json` if it has no extension) and makes it the
    /// current file. Returns false and shows an error if writing fails.
    pub fn save_as(&mut self, mut path: PathBuf) -> bool {
        if path.extension().is_none() {
            path.set_extension("json");
        }
        match file::save(&self.circuit, &path) {
            Ok(()) => {
                self.saved_revision = self.circuit.revision();
                self.path = Some(path);
                true
            }
            Err(e) => {
                self.error = Some(format!(
                    "Couldn't save \u{201c}{}\u{201d}: {e}.",
                    path.display()
                ));
                false
            }
        }
    }

    /// Clicking a switch flips it and clicking a clock steps it one edge; each
    /// is a step of the timing diagram. Other parts ignore the click.
    fn flip(&mut self, id: ComponentId) {
        let Some(kind) = self.circuit.component(id).map(|c| c.kind) else {
            return;
        };
        if matches!(kind, ComponentKind::Switch | ComponentKind::Clock) {
            self.circuit.toggle_switch(id);
            self.circuit.step_clock(id);
            self.pending_flips = true;
            self.timing.step(&self.circuit);
        }
    }

    /// Adds a row to the timing diagram that shows these signals, top bit
    /// first, as a number.
    pub fn show_bus_in_timing(&mut self, bits: Vec<OutputPin>) {
        self.timing.add_bus(&self.circuit, bits);
    }

    /// Adds a signal to the timing diagram.
    pub fn show_in_timing(&mut self, pin: OutputPin) {
        self.timing.add(&self.circuit, pin);
    }

    /// Records a step of the timing diagram for a change made straight to the circuit.
    pub fn timing_step(&mut self) {
        self.timing.step(&self.circuit);
    }

    fn reset_view(&mut self) {
        self.timing.reset();
        self.running.clear();
        self.selection = None;
        self.drag = Drag::None;
        self.context = None;
        self.tool = Tool::Select;
        self.pan = Vec2::ZERO;
    }

    fn modal_open(&self) -> bool {
        self.unsaved_prompt.is_some()
            || self.error.is_some()
            || matches!(self.file_dialog.state(), DialogState::Open)
    }

    fn request(&mut self, action: Discard) {
        self.finish_rename(true);
        if self.has_unsaved_changes() {
            self.unsaved_prompt = Some(action);
        } else {
            self.discard(action);
        }
    }

    fn discard(&mut self, action: Discard) {
        match action {
            Discard::New => {
                self.circuit.clear();
                self.saved_revision = self.circuit.revision();
                self.path = None;
                self.reset_view();
                self.history.reset(&self.circuit);
            }
            Discard::Open => {
                self.point_dialog_at_current_folder();
                self.file_dialog.pick_file();
                self.dialog_purpose = Some(DialogPurpose::Open);
            }
            Discard::Quit => self.quitting = true,
        }
    }

    fn save(&mut self, then: Option<Discard>) {
        self.finish_rename(true);
        match self.path.clone() {
            Some(path) => {
                if self.save_as(path)
                    && let Some(action) = then
                {
                    self.discard(action);
                }
            }
            None => self.show_save_dialog(then),
        }
    }

    fn show_save_dialog(&mut self, then: Option<Discard>) {
        self.finish_rename(true);
        self.point_dialog_at_current_folder();
        let name = match &self.path {
            Some(_) => self.file_name(),
            None => "circuit.json".to_owned(),
        };
        let config = self.file_dialog.config_mut();
        config.default_file_name = name;
        config.default_save_extension = Some(FILE_FILTER.to_owned());
        self.file_dialog.save_file();
        self.dialog_purpose = Some(DialogPurpose::SaveAs { then });
    }

    fn show_export_dialog(&mut self, range: ExportRange) {
        self.finish_rename(true);
        self.point_dialog_at_current_folder();
        let name = match &self.path {
            Some(path) => path.file_stem().map_or_else(
                || "timing-diagram".to_owned(),
                |stem| format!("{}-timing", stem.to_string_lossy()),
            ),
            None => "timing-diagram".to_owned(),
        };
        let name = match (range, self.timing.markers()) {
            (ExportRange::BetweenMarkers, [Some(a), Some(b)]) => {
                format!("{name}-steps-{}-{}", a.min(b), a.max(b))
            }
            _ => name,
        };
        let config = self.file_dialog.config_mut();
        config.default_file_name = format!("{name}.png");
        config.default_save_extension = Some(PNG_FILTER.to_owned());
        self.file_dialog.save_file();
        self.dialog_purpose = Some(DialogPurpose::ExportPng(range));
    }

    /// Writes the whole timing diagram to `path` (adding `.png` if it has no
    /// extension) as dark lines on white. Returns false and shows an error if
    /// there is nothing to draw or writing fails.
    pub fn export_png(&mut self, path: PathBuf) -> bool {
        self.export_png_range(path, ExportRange::Whole)
    }

    /// Like [`Self::export_png`] for just the steps from marker A to marker B,
    /// which keep their step numbers, with only the wiring edits among them.
    pub fn export_png_between_markers(&mut self, path: PathBuf) -> bool {
        self.export_png_range(path, ExportRange::BetweenMarkers)
    }

    fn export_png_range(&mut self, mut path: PathBuf, range: ExportRange) -> bool {
        if path.extension().is_none() {
            path.set_extension("png");
        }
        if self.timing.rows() == 0 {
            self.error = Some("Pick some signals for the timing diagram first.".to_owned());
            return false;
        }
        let snapshot = match range {
            ExportRange::Whole => self.timing.snapshot(&self.circuit),
            ExportRange::BetweenMarkers => self.timing.snapshot_between_markers(&self.circuit),
        };
        let Some(snapshot) = snapshot else {
            self.error = Some("Place markers A and B first.".to_owned());
            return false;
        };
        let (picture, _) = export::render(&snapshot);
        match export::write_png(&picture, &path) {
            Ok(()) => true,
            Err(e) => {
                self.error = Some(format!(
                    "Couldn't save \u{201c}{}\u{201d}: {e}.",
                    path.display()
                ));
                false
            }
        }
    }

    fn point_dialog_at_current_folder(&mut self) {
        if let Some(dir) = self.path.as_deref().and_then(Path::parent) {
            self.file_dialog.config_mut().initial_directory = dir.to_path_buf();
        }
    }

    fn file_dialog_picked(&mut self, path: PathBuf) {
        match self.dialog_purpose.take() {
            Some(DialogPurpose::Open) => self.load(path),
            Some(DialogPurpose::ExportPng(range)) => {
                self.export_png_range(path, range);
            }
            Some(DialogPurpose::SaveAs { then }) => {
                if self.save_as(path)
                    && let Some(action) = then
                {
                    self.discard(action);
                }
            }
            None => {}
        }
    }

    fn unsaved_choice(&mut self, choice: UnsavedChoice) {
        let Some(action) = self.unsaved_prompt.take() else {
            return;
        };
        match choice {
            UnsavedChoice::Save => self.save(Some(action)),
            UnsavedChoice::DontSave => self.discard(action),
            UnsavedChoice::Cancel => {}
        }
    }

    fn handle_close_request(&mut self, ui: &Ui) {
        let close_requested = ui.input(|i| i.viewport().close_requested());
        if close_requested && !self.quitting && self.has_unsaved_changes() {
            ui.ctx().send_viewport_cmd(ViewportCommand::CancelClose);
            self.unsaved_prompt = Some(Discard::Quit);
        }
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo() || self.circuit.revision() != self.history.committed_revision()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    pub fn undo(&mut self) {
        self.step_history(|history, circuit| history.undo(circuit));
    }

    pub fn redo(&mut self) {
        self.step_history(|history, circuit| history.redo(circuit));
    }

    fn step_history(&mut self, step: impl FnOnce(&mut History, &mut Circuit) -> bool) {
        if self.drag != Drag::None {
            return;
        }
        self.finish_rename(true);
        self.history.record(&self.circuit, self.pending_flips);
        self.pending_flips = false;
        if step(&mut self.history, &mut self.circuit) {
            self.context = None;
            if self.selection.is_some_and(|s| !self.selection_exists(s)) {
                self.selection = None;
            }
        }
    }

    fn handle_shortcuts(&mut self, ui: &Ui) {
        // Shift variants first: Ctrl+S would also match Ctrl+Shift+S.
        let [save_as, save, new, open, quit] = ui.input_mut(|i| {
            [SAVE_AS, SAVE, NEW, OPEN, QUIT].map(|shortcut| i.consume_shortcut(&shortcut))
        });
        // While a name is being edited, Ctrl+Z belongs to the text box.
        if self.rename.is_none() {
            let [redo, redo_alt, undo] = ui.input_mut(|i| {
                [REDO, REDO_ALT, UNDO].map(|shortcut| i.consume_shortcut(&shortcut))
            });
            if redo || redo_alt {
                self.redo();
            } else if undo {
                self.undo();
            }
        }
        if save_as {
            self.show_save_dialog(None);
        } else if save {
            self.save(None);
        } else if new {
            self.request(Discard::New);
        } else if open {
            self.request(Discard::Open);
        } else if quit {
            self.request(Discard::Quit);
        }
    }

    fn file_menu(&mut self, ui: &mut Ui) {
        let item = |ui: &mut Ui, text: &str, shortcut: &KeyboardShortcut| {
            let shortcut = ui.ctx().format_shortcut(shortcut);
            ui.add(egui::Button::new(text).shortcut_text(shortcut))
                .clicked()
        };
        if item(ui, "New", &NEW) {
            self.request(Discard::New);
        }
        if item(ui, "Open\u{2026}", &OPEN) {
            self.request(Discard::Open);
        }
        if item(ui, "Save", &SAVE) {
            self.save(None);
        }
        if item(ui, "Save As\u{2026}", &SAVE_AS) {
            self.show_save_dialog(None);
        }
        ui.separator();
        if item(ui, "Quit", &QUIT) {
            self.request(Discard::Quit);
        }
    }

    fn edit_menu(&mut self, ui: &mut Ui) {
        let format = |shortcut| ui.ctx().format_shortcut(shortcut);
        let undo = egui::Button::new("Undo").shortcut_text(format(&UNDO));
        let redo = egui::Button::new("Redo").shortcut_text(format(&REDO));
        if ui.add_enabled(self.can_undo(), undo).clicked() {
            self.undo();
        }
        if ui.add_enabled(self.can_redo(), redo).clicked() {
            self.redo();
        }
    }

    fn file_dialog_ui(&mut self, ui: &Ui) {
        self.file_dialog.update(ui.ctx());
        if let Some(path) = self.file_dialog.take_picked() {
            self.file_dialog_picked(path);
        } else if matches!(self.file_dialog.state(), DialogState::Cancelled) {
            self.dialog_purpose = None;
        }
    }

    fn unsaved_prompt_ui(&mut self, ui: &Ui) {
        let Some(action) = self.unsaved_prompt else {
            return;
        };
        let before = match action {
            Discard::New => "starting a new circuit",
            Discard::Open => "opening another one",
            Discard::Quit => "quitting",
        };
        let mut choice = None;
        let modal = egui::Modal::new(egui::Id::unique("unsaved changes")).show(ui.ctx(), |ui| {
            ui.set_max_width(360.0);
            ui.heading("Save changes?");
            ui.label(format!(
                "\u{201c}{}\u{201d} has changes that aren't saved. Save them before {before}?",
                self.file_name()
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    choice = Some(UnsavedChoice::Save);
                }
                if ui.button("Don't save").clicked() {
                    choice = Some(UnsavedChoice::DontSave);
                }
                if ui.button("Cancel").clicked() {
                    choice = Some(UnsavedChoice::Cancel);
                }
            });
        });
        if choice.is_none() && modal.should_close() {
            choice = Some(UnsavedChoice::Cancel);
        }
        if let Some(choice) = choice {
            self.unsaved_choice(choice);
        }
    }

    fn error_ui(&mut self, ui: &Ui) {
        let Some(message) = &self.error else {
            return;
        };
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::unique("file error")).show(ui.ctx(), |ui| {
            ui.set_max_width(420.0);
            ui.label(message);
            ui.add_space(8.0);
            close = ui.button("OK").clicked();
        });
        if close || modal.should_close() {
            self.error = None;
        }
    }

    /// Screen position of a canvas point, as of the last frame drawn.
    pub fn to_screen(&self, p: Pos2) -> Pos2 {
        p + self.origin()
    }

    fn origin(&self) -> Vec2 {
        self.canvas_rect.min.to_vec2() + self.pan
    }

    fn to_canvas(&self, p: Pos2) -> Pos2 {
        p - self.origin()
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("File", |ui| self.file_menu(ui));
            ui.menu_button("Edit", |ui| self.edit_menu(ui));
            ui.separator();
            let select = ui
                .add(egui::Button::selectable(
                    self.tool == Tool::Select,
                    "Select",
                ))
                .on_hover_text("Move parts, draw wires and flip switches (Esc)");
            if select.clicked() {
                self.tool = Tool::Select;
            }
            ui.separator();
            for kind in ComponentKind::ALL {
                let active = self.tool == Tool::Place(kind);
                let button = ui
                    .add(egui::Button::selectable(active, kind.name()))
                    .on_hover_text(format!(
                        "Click on the canvas to place a {}. Hold Shift to place several.",
                        kind.name()
                    ));
                if button.clicked() {
                    self.tool = if active {
                        Tool::Select
                    } else {
                        Tool::Place(kind)
                    };
                }
            }
            ui.separator();
            let mut hz = self.clock_hz;
            ui.label("Clock speed");
            let speed = ui
                .add(
                    egui::Slider::new(&mut hz, CLOCK_HZ)
                        .logarithmic(true)
                        .suffix(" Hz"),
                )
                .on_hover_text("How fast running clocks go, in full cycles per second");
            if speed.changed() {
                self.set_clock_hz(hz);
            }
            ui.separator();
            let delete = ui.add_enabled(self.selection.is_some(), egui::Button::new("Delete"));
            if delete
                .on_hover_text("Delete the selected part or wire (Del)")
                .clicked()
            {
                self.delete_selection();
            }
        });
    }

    fn status_bar(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let hint = match (self.tool, self.drag) {
                (Tool::Place(kind), _) => format!(
                    "Click to place a {}. Shift-click to place several, Esc to stop.",
                    kind.name()
                ),
                (_, Drag::Wiring { .. }) => "Release on another pin to connect.".to_owned(),
                _ => "Drag pin to pin to wire · Click a switch to flip it, a clock to step it · \
                      Drag a part to move it, empty space to pan · Right-click or Del to delete"
                    .to_owned(),
            };
            ui.label(hint);
            if !self.circuit.is_stable() {
                ui.separator();
                ui.colored_label(
                    Color32::from_rgb(255, 170, 60),
                    "⚠ A feedback loop keeps oscillating; values shown are not settled.",
                );
            }
        });
    }

    fn delete_selection(&mut self) {
        match self.selection.take() {
            Some(Selection::Component(id)) => self.circuit.remove(id),
            Some(Selection::Wire(to)) => self.circuit.disconnect(to),
            None => {}
        }
    }

    fn delete(&mut self, hit: Hit) {
        match hit {
            Hit::Body(id) | Hit::Label(id) | Hit::ClockRun(id) => self.circuit.remove(id),
            Hit::Pin(pin) => self.circuit.remove(pin.component()),
            Hit::Wire(to) => self.circuit.disconnect(to),
        }
        if self.selection.is_some_and(|s| !self.selection_exists(s)) {
            self.selection = None;
        }
    }

    fn selection_exists(&self, s: Selection) -> bool {
        match s {
            Selection::Component(id) => self.circuit.component(id).is_some(),
            Selection::Wire(to) => self.circuit.wire_into(to).is_some(),
        }
    }

    fn hit_pin(&self, p: Pos2) -> Option<Pin> {
        self.circuit
            .components()
            .iter()
            .flat_map(layout::pins)
            .map(|(pin, at)| (pin, at.distance(p)))
            .filter(|&(_, d)| d <= PIN_HIT_RADIUS)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(pin, _)| pin)
    }

    fn hit(&self, p: Pos2) -> Option<Hit> {
        if let Some(pin) = self.hit_pin(p) {
            return Some(Hit::Pin(pin));
        }
        if let Some(c) = self
            .circuit
            .components()
            .iter()
            .rev()
            .find(|c| layout::label_rect(c).is_some_and(|r| r.contains(p)))
        {
            return Some(Hit::Label(c.id));
        }
        if let Some(c) = self
            .circuit
            .components()
            .iter()
            .rev()
            .find(|c| layout::clock_button_rect(c).is_some_and(|r| r.contains(p)))
        {
            return Some(Hit::ClockRun(c.id));
        }
        // Later components are drawn on top, so they win.
        if let Some(c) = self
            .circuit
            .components()
            .iter()
            .rev()
            .find(|c| layout::body_rect(c).expand(2.0).contains(p))
        {
            return Some(Hit::Body(c.id));
        }
        let obstacles = route::obstacles(self.circuit.components());
        self.circuit
            .wires()
            .iter()
            .rev()
            .find(|w| {
                layout::distance_to_polyline(p, &self.wire_path(w, &obstacles)) <= WIRE_HIT_DISTANCE
            })
            .map(|w| Hit::Wire(w.to))
    }

    fn wire_ends(&self, wire: &Wire) -> (Pos2, Pos2) {
        let src = self
            .circuit
            .component(wire.from.component)
            .expect("wire source exists");
        let dst = self
            .circuit
            .component(wire.to.component)
            .expect("wire target exists");
        (
            layout::output_pin_pos(src, wire.from.index),
            layout::input_pin_pos(dst, wire.to.index),
        )
    }

    /// The points a wire runs through, in canvas coordinates.
    fn wire_path(&self, wire: &Wire, obstacles: &route::Obstacles) -> Vec<Pos2> {
        let (from, to) = self.wire_ends(wire);
        route::wire_path(from, to, obstacles)
    }

    fn pin_pos(&self, pin: Pin) -> Option<Pos2> {
        let c = self.circuit.component(pin.component())?;
        Some(match pin {
            Pin::Input(p) => layout::input_pin_pos(c, p.index),
            Pin::Output(p) => layout::output_pin_pos(c, p.index),
        })
    }

    fn canvas(&mut self, ui: &mut Ui) {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, "Circuit"));
        self.canvas_rect = response.rect;
        let pointer = response.hover_pos().map(|p| self.to_canvas(p));
        let hovered = pointer.and_then(|p| self.hit(p));

        if !self.modal_open() && self.rename.is_none() {
            self.handle_keys(ui);
        }
        self.handle_pointer(ui, &response, hovered);

        // Wiring target: a pin of the opposite kind under the pointer.
        let target = match self.drag {
            Drag::Wiring { from } => pointer.and_then(|p| self.hit_pin(p)).filter(|to| {
                matches!(
                    (from, to),
                    (Pin::Input(_), Pin::Output(_)) | (Pin::Output(_), Pin::Input(_))
                )
            }),
            _ => None,
        };
        let highlighted_pin = match (self.drag, hovered) {
            (Drag::Wiring { .. }, _) => target,
            (Drag::None, Some(Hit::Pin(pin))) if self.tool == Tool::Select => Some(pin),
            _ => None,
        };

        self.set_cursor(ui, hovered);
        self.paint(&painter, pointer, highlighted_pin);
        self.rename_ui(ui);

        response.context_menu(|ui| self.context_menu(ui));
    }

    fn handle_keys(&mut self, ui: &Ui) {
        let (escape, delete, rename) = ui.input(|i| {
            (
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
                i.key_pressed(Key::F2),
            )
        });
        if rename && let Some(Selection::Component(id)) = self.selection {
            self.start_rename(id);
        }
        if escape {
            self.tool = Tool::Select;
            self.drag = Drag::None;
            self.selection = None;
        }
        if delete && ui.memory(|m| m.focused().is_none()) {
            self.delete_selection();
        }
    }

    fn handle_pointer(&mut self, ui: &Ui, response: &egui::Response, hovered: Option<Hit>) {
        if response.drag_started_by(PointerButton::Primary) {
            let start = ui
                .input(|i| i.pointer.press_origin())
                .map(|p| self.to_canvas(p));
            self.drag = match start.and_then(|p| Some((p, self.hit(p)?))) {
                Some((_, Hit::Pin(from))) if self.tool == Tool::Select => Drag::Wiring { from },
                Some((p, Hit::Body(id) | Hit::Label(id) | Hit::ClockRun(id))) => {
                    let pos = self.circuit.component(id).map_or(p, |c| c.pos);
                    self.selection = Some(Selection::Component(id));
                    Drag::Moving { id, grab: p - pos }
                }
                _ => Drag::Panning,
            };
        }

        if response.dragged_by(PointerButton::Primary) {
            match self.drag {
                Drag::Moving { id, grab } => {
                    if let Some(p) = response.interact_pointer_pos() {
                        let pos = layout::snap(self.to_canvas(p) - grab);
                        self.circuit.move_to(id, pos);
                    }
                }
                Drag::Panning => self.pan += response.drag_delta(),
                Drag::Wiring { .. } | Drag::None => {}
            }
        }

        if response.drag_stopped() {
            if let Drag::Wiring { from } = self.drag {
                let end = response.interact_pointer_pos().map(|p| self.to_canvas(p));
                if let Some(to) = end.and_then(|p| self.hit_pin(p)) {
                    // Mismatched pins (two inputs, two outputs) just don't connect.
                    if let Ok(wire) = self.circuit.connect(from, to) {
                        self.selection = Some(Selection::Wire(wire.to));
                    }
                }
            }
            self.drag = Drag::None;
        }

        if response.clicked() {
            let Some(p) = response.interact_pointer_pos().map(|p| self.to_canvas(p)) else {
                return;
            };
            match self.tool {
                Tool::Place(kind) => {
                    let id = self
                        .circuit
                        .add(kind, layout::placement_for_center(kind, p));
                    self.selection = Some(Selection::Component(id));
                    if !ui.input(|i| i.modifiers.shift) {
                        self.tool = Tool::Select;
                    }
                }
                Tool::Select => {
                    self.selection = match hovered {
                        Some(Hit::Body(id)) => {
                            self.flip(id);
                            Some(Selection::Component(id))
                        }
                        Some(Hit::ClockRun(id)) => {
                            self.set_running(id, !self.is_running(id));
                            Some(Selection::Component(id))
                        }
                        Some(Hit::Label(id)) => Some(Selection::Component(id)),
                        Some(Hit::Pin(pin)) => Some(Selection::Component(pin.component())),
                        Some(Hit::Wire(to)) => Some(Selection::Wire(to)),
                        None => None,
                    };
                }
            }
        }

        // A quick click just before the double-click makes egui count a
        // triple-click, which should rename too.
        let multi_click = ui.input(|i| {
            i.pointer.button_double_clicked(PointerButton::Primary)
                || i.pointer.button_triple_clicked(PointerButton::Primary)
        });
        if response.clicked()
            && multi_click
            && self.tool == Tool::Select
            && let Some(Hit::Label(id)) = hovered
        {
            self.start_rename(id);
        }

        if response.secondary_clicked()
            && let Some(p) = response.interact_pointer_pos().map(|p| self.to_canvas(p))
        {
            self.context = Some((self.hit(p), p));
        }
    }

    fn context_menu(&mut self, ui: &mut Ui) {
        let Some((hit, at)) = self.context else {
            ui.close();
            return;
        };
        match hit {
            Some(hit) => {
                if let Hit::Body(id) | Hit::Label(id) | Hit::ClockRun(id) = hit
                    && self.is_clock(id)
                {
                    let running = self.is_running(id);
                    let toggle = if running { "Stop clock" } else { "Run clock" };
                    if ui.button(toggle).clicked() {
                        self.set_running(id, !running);
                        self.context = None;
                        ui.close();
                    }
                    if ui.button("Step one edge").clicked() {
                        self.flip(id);
                        self.context = None;
                        ui.close();
                    }
                }
                if let Hit::Body(id) | Hit::Pin(Pin::Input(InputPin { component: id, .. })) = hit {
                    self.input_count_menu(ui, id);
                }
                if let Hit::Body(id) | Hit::Label(id) | Hit::ClockRun(id) = hit
                    && self.can_rename(id)
                    && ui.button("Rename\u{2026}").clicked()
                {
                    self.start_rename(id);
                    self.context = None;
                }
                if let Hit::Body(id) | Hit::Label(id) | Hit::ClockRun(id) = hit {
                    self.timing_menu(ui, id);
                }
                let what = match hit {
                    Hit::Wire(_) => "Delete wire",
                    Hit::Body(_) | Hit::Label(_) | Hit::ClockRun(_) | Hit::Pin(_) => "Delete part",
                };
                if ui.button(what).clicked() {
                    self.delete(hit);
                    self.context = None;
                }
            }
            None => {
                ui.label("Place here");
                for kind in ComponentKind::ALL {
                    if ui.button(kind.name()).clicked() {
                        let id = self
                            .circuit
                            .add(kind, layout::placement_for_center(kind, at));
                        self.selection = Some(Selection::Component(id));
                        self.context = None;
                    }
                }
            }
        }
    }

    /// Items that put a part's signals in the timing diagram or take them out.
    fn timing_menu(&mut self, ui: &mut Ui, id: ComponentId) {
        let pins: Vec<_> = timing::candidates(&self.circuit)
            .into_iter()
            .filter(|p| p.component == id)
            .collect();
        for pin in &pins {
            let Some(name) = timing::signal_name(&self.circuit, *pin) else {
                continue;
            };
            let text = if self.timing.contains(*pin) {
                format!("Hide {name} from timing diagram")
            } else {
                format!("Show {name} in timing diagram")
            };
            if ui.button(text).clicked() {
                self.timing.toggle(&self.circuit, *pin);
                self.context = None;
                ui.close();
            }
        }
    }

    /// Choices of how many inputs a gate has, for gates that can have more than two.
    fn input_count_menu(&mut self, ui: &mut Ui, id: ComponentId) {
        let Some(c) = self.circuit.component(id) else {
            return;
        };
        let range = c.kind.input_range();
        if range.start() == range.end() {
            return;
        }
        let current = c.input_count();
        for count in range {
            if ui
                .selectable_label(count == current, format!("{count} inputs"))
                .clicked()
            {
                self.circuit.set_input_count(id, count);
                if self.selection.is_some_and(|s| !self.selection_exists(s)) {
                    self.selection = None;
                }
                self.context = None;
                ui.close();
            }
        }
        ui.separator();
    }

    fn set_cursor(&self, ui: &Ui, hovered: Option<Hit>) {
        let icon = match (self.drag, self.tool, hovered) {
            (Drag::Moving { .. } | Drag::Panning, _, _) => CursorIcon::Grabbing,
            (Drag::Wiring { .. }, _, _) | (_, Tool::Select, Some(Hit::Pin(_))) => {
                CursorIcon::Crosshair
            }
            (_, Tool::Place(_), _) => CursorIcon::Copy,
            (_, _, Some(Hit::ClockRun(_))) => CursorIcon::PointingHand,
            (_, _, Some(Hit::Body(id)))
                if self
                    .circuit
                    .component(id)
                    .is_some_and(|c| c.kind.is_source()) =>
            {
                CursorIcon::PointingHand
            }
            (_, _, Some(Hit::Body(_))) => CursorIcon::Grab,
            (_, _, Some(Hit::Label(_))) => CursorIcon::Text,
            (_, _, Some(Hit::Wire(_))) => CursorIcon::PointingHand,
            _ => return,
        };
        ui.ctx().set_cursor_icon(icon);
    }

    fn is_clock(&self, id: ComponentId) -> bool {
        self.circuit
            .component(id)
            .is_some_and(|c| c.kind == ComponentKind::Clock)
    }

    fn can_rename(&self, id: ComponentId) -> bool {
        self.circuit
            .component(id)
            .is_some_and(|c| layout::label_rect(c).is_some())
    }

    /// Opens a text box over the name of a switch or lamp.
    pub fn start_rename(&mut self, id: ComponentId) {
        if !self.can_rename(id) {
            return;
        }
        self.finish_rename(true);
        let text = self
            .circuit
            .component(id)
            .map(|c| c.label.clone())
            .unwrap_or_default();
        self.selection = Some(Selection::Component(id));
        self.rename = Some(Rename {
            id,
            text,
            just_started: true,
        });
    }

    /// The part whose name is being edited, if any.
    pub fn renaming(&self) -> Option<ComponentId> {
        self.rename.as_ref().map(|r| r.id)
    }

    /// Closes the rename box, applying the new name if `keep` is set and the
    /// name is allowed. A blank or taken name leaves the old one in place.
    fn finish_rename(&mut self, keep: bool) {
        let Some(rename) = self.rename.take() else {
            return;
        };
        if keep {
            let _ = self.circuit.rename(rename.id, &rename.text);
        }
    }

    fn rename_ui(&mut self, ui: &mut Ui) {
        let origin = self.origin();
        let Some(rename) = &mut self.rename else {
            return;
        };
        let Some(label) = self
            .circuit
            .component(rename.id)
            .and_then(layout::label_rect)
        else {
            self.rename = None;
            return;
        };
        let rect = Rect::from_center_size(
            label.center() + origin,
            Vec2::new(label.width().max(90.0), 22.0),
        );
        let id = egui::Id::unique(("rename", rename.id));
        let output = ui
            .scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                egui::TextEdit::singleline(&mut rename.text)
                    .id(id)
                    .char_limit(MAX_NAME_CHARS)
                    .align(egui::Align2::CENTER_CENTER)
                    .desired_width(rect.width())
                    .show(ui)
            })
            .inner;
        output
            .response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Name"));

        if rename.just_started {
            rename.just_started = false;
            output.response.request_focus();
            let mut state = output.state;
            state
                .cursor
                .set_char_range(Some(egui::text_selection::CCursorRange::select_all_str(
                    &rename.text,
                )));
            state.store(ui.ctx(), id);
            return;
        }

        let taken =
            self.circuit.rename_problem(rename.id, &rename.text) == Some(RenameError::Taken);
        if taken {
            let message = format!(
                "Another part is already called \u{201c}{}\u{201d}.",
                rename.text.trim()
            );
            // Above the box, so it doesn't hide the part being renamed.
            egui::Area::new(id.with("taken"))
                .order(egui::Order::Tooltip)
                .fixed_pos(Pos2::new(rect.center().x, rect.top() - 4.0))
                .pivot(egui::Align2::CENTER_BOTTOM)
                .interactable(false)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.colored_label(ui.visuals().error_fg_color, message);
                    });
                });
        }

        if output.response.lost_focus() {
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                self.finish_rename(false);
            } else if taken {
                // Refuse the name: keep the box open until it's fixed or cancelled.
                output.response.request_focus();
            } else {
                self.finish_rename(true);
            }
        }
    }

    fn paint(&self, painter: &Painter, pointer: Option<Pos2>, highlighted_pin: Option<Pin>) {
        let origin = self.origin();
        let rect = self.canvas_rect;
        painter.rect_filled(rect, 0.0, Color32::from_gray(24));

        let step = GRID * 2.0;
        let first = |min: f32, offset: f32| min + (offset - min).rem_euclid(step);
        let mut y = first(rect.top(), origin.y);
        while y < rect.bottom() {
            let mut x = first(rect.left(), origin.x);
            while x < rect.right() {
                painter.circle_filled(Pos2::new(x, y), 1.0, Color32::from_gray(55));
                x += step;
            }
            y += step;
        }

        let obstacles = route::obstacles(self.circuit.components());
        for w in self.circuit.wires() {
            let path: Vec<Pos2> = self
                .wire_path(w, &obstacles)
                .into_iter()
                .map(|p| p + origin)
                .collect();
            let selected = self.selection == Some(Selection::Wire(w.to));
            draw::wire(painter, &path, self.circuit.output_value(w.from), selected);
        }

        if let (Drag::Wiring { from }, Some(p)) = (self.drag, pointer)
            && let Some(at) = self.pin_pos(from)
        {
            let (a, b) = match from {
                Pin::Output(_) => (at, p),
                Pin::Input(_) => (p, at),
            };
            let curve = layout::wire_curve(a + origin, b + origin);
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                curve,
                false,
                Color32::TRANSPARENT,
                Stroke::new(2.0, draw::SELECTED),
            ));
        }

        let empty = self.timing.empty_inputs(&self.circuit);
        for c in self.circuit.components() {
            let inputs: Vec<(Pos2, bool)> = (0..c.input_count())
                .map(|index| {
                    let pin = InputPin {
                        component: c.id,
                        index,
                    };
                    (
                        layout::input_pin_pos(c, index) + origin,
                        self.circuit.input_value(pin),
                    )
                })
                .collect();
            let outputs: Vec<(Pos2, bool)> = (0..c.kind.output_count())
                .map(|index| (layout::output_pin_pos(c, index) + origin, c.output(index)))
                .collect();
            draw::body(
                painter,
                &draw::Body {
                    kind: c.kind,
                    rect: layout::body_rect(c).translate(origin),
                    label: &c.label,
                    value: c.value(),
                    input_pins: &inputs,
                    output_pins: &outputs,
                    selected: self.selection == Some(Selection::Component(c.id)),
                    running: self.running.contains(&c.id),
                    button: layout::clock_button_rect(c).map(|r| r.translate(origin)),
                },
            );
            for (pin, at) in layout::pins(c) {
                let high = match pin {
                    Pin::Input(p) => self.circuit.input_value(p),
                    Pin::Output(p) => c.output(p.index),
                };
                draw::pin(painter, at + origin, high, highlighted_pin == Some(pin));
                if let Pin::Input(p) = pin
                    && empty.contains(&p)
                {
                    draw::empty_pin(painter, at + origin);
                }
            }
        }

        if let (Tool::Place(kind), Some(p)) = (self.tool, pointer) {
            let ghost = Rect::from_min_size(
                layout::placement_for_center(kind, p) + origin,
                layout::body_size(kind),
            );
            painter.rect_stroke(
                ghost,
                4.0,
                Stroke::new(1.0, draw::SELECTED.gamma_multiply(0.7)),
                egui::StrokeKind::Inside,
            );
        }
    }
}
