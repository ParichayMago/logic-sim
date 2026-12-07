//! Draws the timing diagram as a picture for a report: dark lines on white,
//! with the signal names and step numbers. Everything is axis-aligned, so it is
//! drawn straight into a grey-scale pixel buffer.

use std::path::Path;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};

use crate::timing::{self, Snapshot};

const WHITE: u8 = 255;
const BLACK: u8 = 0;
const GRID: u8 = 205;
const GRID_LABELLED: u8 = 150;
const BAND: u8 = 232;
const MARKER: u8 = 70;

const MARGIN: f32 = 24.0;
const ROW_HEIGHT: f32 = 68.0;
const WAVE_INSET: f32 = 17.0;
const AXIS_HEIGHT: f32 = 40.0;
const MARKER_STRIP: f32 = 40.0;
const NAME_SIZE: f32 = 26.0;
const STEP_SIZE: f32 = 21.0;
const MARKER_SIZE: f32 = 23.0;
const LINE: f32 = 3.0;
const LABEL_GAP: f32 = 28.0;
/// How wide the plot may get before step numbers are thinned out.
const MAX_PLOT_WIDTH: f32 = 2600.0;
const PREFERRED_PLOT_WIDTH: f32 = 1600.0;
const MAX_COLUMN_WIDTH: f32 = 80.0;
/// Sizes a bus's number is tried at, biggest first.
const BUS_TEXT_SIZES: [f32; 5] = [NAME_SIZE, 22.0, 19.0, 16.0, 14.0];
const MIN_SLANT: f32 = 4.0;
const MAX_SLANT: f32 = 14.0;
const BUS_TEXT_PADDING: f32 = 8.0;

pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// One byte per pixel, 255 is white.
    pub pixels: Vec<u8>,
}

impl Picture {
    fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![WHITE; (width * height) as usize],
        }
    }

    pub fn pixel(&self, x: u32, y: u32) -> u8 {
        self.pixels[(y * self.width + x) as usize]
    }

    fn fill(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, shade: u8) {
        let clamp = |v: f32, max: u32| (v.round().max(0.0) as u32).min(max);
        let (x0, x1) = (clamp(x0, self.width), clamp(x1, self.width));
        let (y0, y1) = (clamp(y0, self.height), clamp(y1, self.height));
        for y in y0..y1 {
            for x in x0..x1 {
                let p = &mut self.pixels[(y * self.width + x) as usize];
                *p = (*p).min(shade);
            }
        }
    }

    /// A line at any angle, drawn as a trail of small squares.
    fn line(&mut self, from: (f32, f32), to: (f32, f32), thickness: f32, shade: u8) {
        let length = (to.0 - from.0)
            .abs()
            .max((to.1 - from.1).abs())
            .ceil()
            .max(1.0);
        let steps = length as u32;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let x = from.0 + (to.0 - from.0) * t;
            let y = from.1 + (to.1 - from.1) * t;
            self.fill(
                x - thickness / 2.0,
                y - thickness / 2.0,
                x + thickness / 2.0,
                y + thickness / 2.0,
                shade,
            );
        }
    }

    /// Paints a rectangle white, over whatever is there.
    fn clear(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        let clamp = |v: f32, max: u32| (v.round().max(0.0) as u32).min(max);
        let (x0, x1) = (clamp(x0, self.width), clamp(x1, self.width));
        let (y0, y1) = (clamp(y0, self.height), clamp(y1, self.height));
        for y in y0..y1 {
            for x in x0..x1 {
                self.pixels[(y * self.width + x) as usize] = WHITE;
            }
        }
    }

    fn hline(&mut self, x0: f32, x1: f32, y: f32, thickness: f32, shade: u8) {
        self.fill(x0, y - thickness / 2.0, x1, y + thickness / 2.0, shade);
    }

    fn vline(&mut self, x: f32, y0: f32, y1: f32, thickness: f32, shade: u8) {
        self.fill(x - thickness / 2.0, y0, x + thickness / 2.0, y1, shade);
    }

    /// Writes `text` with its left end at `x` and its baseline at `baseline`.
    fn text(&mut self, font: &FontRef, size: f32, x: f32, baseline: f32, text: &str) {
        let scaled = font.as_scaled(PxScale::from(size));
        let mut caret = x;
        for ch in text.chars() {
            let id = scaled.glyph_id(ch);
            let glyph = id.with_scale_and_position(PxScale::from(size), point(caret, baseline));
            if let Some(outline) = font.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                outline.draw(|gx, gy, coverage| {
                    let px = bounds.min.x as i32 + gx as i32;
                    let py = bounds.min.y as i32 + gy as i32;
                    if px < 0 || py < 0 || px >= self.width as i32 || py >= self.height as i32 {
                        return;
                    }
                    let p = &mut self.pixels[(py as u32 * self.width + px as u32) as usize];
                    *p = (f32::from(*p) * (1.0 - coverage)).round() as u8;
                });
            }
            caret += scaled.h_advance(id);
        }
    }
}

fn font() -> FontRef<'static> {
    FontRef::try_from_slice(epaint_default_fonts::HACK_REGULAR).expect("the built-in font is valid")
}

fn text_width(font: &FontRef, size: f32, text: &str) -> f32 {
    let scaled = font.as_scaled(PxScale::from(size));
    text.chars()
        .map(|c| scaled.h_advance(scaled.glyph_id(c)))
        .sum()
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

/// Where things are in the picture, so tests can look at exact pixels.
pub struct Geometry {
    pub plot_left: f32,
    pub column_width: f32,
    /// Top of the first row.
    pub rows_top: f32,
    pub row_height: f32,
    /// Every `label_every`-th step has a number.
    pub label_every: usize,
    pub wave_inset: f32,
    pub line: f32,
}

impl Geometry {
    pub fn column_left(&self, column: usize) -> f32 {
        self.plot_left + column as f32 * self.column_width
    }

    pub fn high_y(&self, row: usize) -> f32 {
        self.rows_top + row as f32 * self.row_height + self.wave_inset
    }

    pub fn low_y(&self, row: usize) -> f32 {
        self.rows_top + (row + 1) as f32 * self.row_height - self.wave_inset
    }
}

pub fn render(snapshot: &Snapshot) -> (Picture, Geometry) {
    let font = font();
    let columns = snapshot.rows.first().map_or(0, |r| r.values.len()).max(1);
    let rows = snapshot.rows.len();
    let last_step = snapshot.first_step + columns - 1;

    let name_width = snapshot
        .rows
        .iter()
        .map(|r| text_width(&font, NAME_SIZE, &r.name))
        .fold(text_width(&font, STEP_SIZE, "Step"), f32::max);
    let plot_left = MARGIN + name_width + LABEL_GAP;

    // Number every step if the picture stays a sensible width, otherwise every
    // 2nd, 5th, 10th, … so the numbers never touch.
    let needed = text_width(&font, STEP_SIZE, &last_step.to_string()) + 10.0;
    let mut label_every = 1;
    while columns as f32 * needed / label_every as f32 > MAX_PLOT_WIDTH {
        label_every = nice_interval(label_every as f32 + 1.0);
    }
    // A bus's numbers need room too. Judge by the shortest stretch that has both
    // ends in view, and widen the columns for it as far as the picture may grow.
    let smallest = BUS_TEXT_SIZES[BUS_TEXT_SIZES.len() - 1];
    let bus_need = snapshot
        .rows
        .iter()
        .filter(|r| r.bits > 1)
        .filter_map(|r| {
            let runs = timing::runs(&r.values);
            let inner = runs.get(1..runs.len().saturating_sub(1))?;
            let shortest = inner.iter().map(|run| run.end - run.start).min()?;
            let widest = inner
                .iter()
                .map(|run| timing::value_text(r.bits, r.format, Some(run.value)))
                .map(|t| text_width(&font, smallest, &t))
                .fold(0.0, f32::max);
            // The 3 is the gap kept between neighbouring shapes.
            Some((widest + BUS_TEXT_PADDING + 2.0 * MIN_SLANT + 3.0) / shortest as f32)
        })
        .fold(0.0, f32::max)
        .min(MAX_PLOT_WIDTH / columns as f32);
    let column_width = (PREFERRED_PLOT_WIDTH / columns as f32)
        .max(needed / label_every as f32)
        .max(bus_need)
        .min(MAX_COLUMN_WIDTH);

    let has_markers = snapshot.markers.iter().any(Option::is_some);
    let strip = if has_markers { MARKER_STRIP } else { 0.0 };
    let axis_top = MARGIN + strip;
    let rows_top = axis_top + AXIS_HEIGHT;
    let plot_right = plot_left + columns as f32 * column_width;
    let width = (plot_right + MARGIN).ceil() as u32;
    let height = (rows_top + rows as f32 * ROW_HEIGHT + MARGIN).ceil() as u32;
    let mut picture = Picture::new(width, height);
    let geometry = Geometry {
        plot_left,
        column_width,
        rows_top,
        row_height: ROW_HEIGHT,
        label_every,
        wave_inset: WAVE_INSET,
        line: LINE,
    };
    let bottom = rows_top + rows as f32 * ROW_HEIGHT;

    // Markers: a light band over the step, behind everything else.
    let marker_columns: Vec<(usize, usize)> = snapshot
        .markers
        .iter()
        .enumerate()
        .filter_map(|(i, m)| Some((i, (*m)?.checked_sub(snapshot.first_step)?)))
        .filter(|&(_, column)| column < columns)
        .collect();
    for &(_, column) in &marker_columns {
        let x = geometry.column_left(column);
        picture.fill(x, axis_top, x + column_width, bottom, BAND);
    }
    for &(_, column) in &marker_columns {
        picture.vline(geometry.column_left(column), MARGIN, bottom, 2.0, MARKER);
    }

    // Step numbers and a grid line at every step.
    picture.text(
        &font,
        STEP_SIZE,
        MARGIN,
        axis_top + AXIS_HEIGHT * 0.68,
        "Step",
    );
    for column in 0..=columns {
        let step = snapshot.first_step + column;
        let labelled = step.is_multiple_of(label_every);
        let x = geometry.column_left(column);
        let (shade, thickness) = if labelled {
            (GRID_LABELLED, 1.5)
        } else {
            (GRID, 1.0)
        };
        picture.vline(x, axis_top + AXIS_HEIGHT * 0.8, bottom, thickness, shade);
        if labelled && column < columns {
            let text = step.to_string();
            let w = text_width(&font, STEP_SIZE, &text);
            let tx = x + (column_width - w) / 2.0;
            picture.text(&font, STEP_SIZE, tx, axis_top + AXIS_HEIGHT * 0.68, &text);
        }
    }
    picture.hline(MARGIN, plot_right, rows_top, 2.0, BLACK);

    for (row, data) in snapshot.rows.iter().enumerate() {
        let top = rows_top + row as f32 * ROW_HEIGHT;
        let name = &data.name;
        picture.text(
            &font,
            NAME_SIZE,
            MARGIN,
            top + ROW_HEIGHT / 2.0 + NAME_SIZE * 0.35,
            name,
        );
        picture.hline(MARGIN, plot_right, top + ROW_HEIGHT, 1.0, GRID_LABELLED);

        if data.bits > 1 {
            let (high, low) = (geometry.high_y(row), geometry.low_y(row));
            let mid = (high + low) / 2.0;
            for run in timing::runs(&data.values) {
                let (a, b) = (
                    geometry.column_left(run.start),
                    geometry.column_left(run.end),
                );
                // A little inside the run, so neighbouring shapes never touch.
                let (a, b) = (a + 1.5, b - 1.5);
                let text = timing::value_text(data.bits, data.format, Some(run.value));
                // The biggest number that fits, then as much slant as is left.
                let fit = BUS_TEXT_SIZES.into_iter().find_map(|size| {
                    let w = text_width(&font, size, &text);
                    let slant = ((b - a - w - BUS_TEXT_PADDING) / 2.0).min(MAX_SLANT);
                    (slant >= MIN_SLANT.min((b - a) / 3.0)).then_some((size, w, slant))
                });
                let slant = fit.map_or(((b - a) / 3.0).min(MAX_SLANT), |(_, _, slant)| slant);
                let corners = [
                    (a + slant, high),
                    (b - slant, high),
                    (b, mid),
                    (b - slant, low),
                    (a + slant, low),
                    (a, mid),
                ];
                for i in 0..corners.len() {
                    let next = corners[(i + 1) % corners.len()];
                    picture.line(corners[i], next, LINE, BLACK);
                }
                if let Some((size, w, _)) = fit {
                    let tx = (a + b - w) / 2.0;
                    picture.clear(tx - 3.0, mid - size * 0.5, tx + w + 3.0, mid + size * 0.5);
                    picture.text(&font, size, tx, mid + size * 0.35, &text);
                }
            }
            continue;
        }

        let y = |level: bool| {
            if level {
                geometry.high_y(row)
            } else {
                geometry.low_y(row)
            }
        };
        let mut previous: Option<bool> = None;
        for (column, &value) in data.values.iter().enumerate() {
            let level = value.map(|v| v != 0);
            if let Some(level) = level {
                let (a, b) = (
                    geometry.column_left(column),
                    geometry.column_left(column + 1),
                );
                if let Some(before) = previous
                    && before != level
                {
                    let (y0, y1) = (y(before).min(y(level)), y(before).max(y(level)));
                    picture.vline(a, y0 - LINE / 2.0, y1 + LINE / 2.0, LINE, BLACK);
                }
                picture.hline(a, b, y(level), LINE, BLACK);
            }
            previous = level;
        }
    }

    for &(i, column) in &marker_columns {
        let x = geometry.column_left(column);
        let step = snapshot.first_step + column;
        let text = format!("{} {step}", ["A", "B"][i]);
        let w = text_width(&font, MARKER_SIZE, &text);
        // Outward from the other marker, so the two labels never meet.
        let other_is_right = snapshot.markers.iter().flatten().any(|&o| o > step);
        let tx = if other_is_right { x - 6.0 - w } else { x + 6.0 };
        picture.text(&font, MARKER_SIZE, tx, MARGIN + MARKER_STRIP * 0.55, &text);
    }
    if let [Some(a), Some(b)] = snapshot.markers
        && let (Some(ca), Some(cb)) = (
            a.checked_sub(snapshot.first_step),
            b.checked_sub(snapshot.first_step),
        )
        && ca < columns
        && cb < columns
    {
        let apart = a.abs_diff(b);
        let text = format!("{apart} {}", if apart == 1 { "step" } else { "steps" });
        let (x0, x1) = (
            geometry.column_left(ca.min(cb)),
            geometry.column_left(ca.max(cb)),
        );
        let w = text_width(&font, MARKER_SIZE, &text);
        let y = MARGIN + MARKER_STRIP * 0.8;
        picture.hline(x0, x1, y, 2.0, MARKER);
        if x1 - x0 > w + 16.0 {
            let tx = (x0 + x1 - w) / 2.0;
            picture.text(&font, MARKER_SIZE, tx, MARGIN + MARKER_STRIP * 0.55, &text);
        }
    }

    (picture, geometry)
}

pub fn write_png(picture: &Picture, path: &Path) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut encoder =
        png::Encoder::new(std::io::BufWriter::new(file), picture.width, picture.height);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&picture.pixels)
        .map_err(|e| e.to_string())
}
