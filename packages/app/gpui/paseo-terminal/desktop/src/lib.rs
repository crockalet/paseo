//! Paints a `PaseoTerminalView` frame: one shaped line per cell at its column, so a cluster is
//! never split or drifted by the font's own advance (docs/terminal-rendering.md).

rn_gpui_module::include_specs!();
mod frame;
mod glyphs;
mod input;
mod keys;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use frame::{cell_selected, decode_row, layout_row, Row};
use gpui::{
    canvas, div, fill, font, point, px, rgba, size, AnyElement, App, Bounds, ContentMask, FontStyle,
    FontWeight, Hsla, IntoElement, PathBuilder, ShapedLine, SharedString, Styled, StrikethroughStyle, TextAlign, TextRun,
    UnderlineStyle, Window,
};
use react_native_gpui::host_component::register_component;

const DEFAULT_FOREGROUND: u32 = 0xffe5_e5e5;

struct Scene {
    columns: u32,
    rows: Vec<Rc<Row>>,
    cursor: Option<(u32, u32)>,
    selection: Option<((i32, i32), (i32, i32))>,
    background: u32,
    cursor_color: u32,
    selection_color: u32,
    family: String,
    font_size: f32,
}

struct Terminal {
    scene: Rc<Scene>,
    row_sources: Vec<String>,
    reported: Rc<Cell<(f32, f32)>>,
    cache: Rc<RowCache>,
    events: PaseoTerminalEventSender,
}

fn argb(value: f64) -> u32 {
    value as i64 as u32
}

fn color(argb: u32) -> Hsla {
    rgba(((argb & 0x00ff_ffff) << 8) | (argb >> 24)).into()
}

fn visible(argb: u32) -> bool {
    argb >> 24 != 0
}

// The prop may be a CSS list such as `"Menlo", monospace`; GPUI takes one family.
fn first_family(raw: &str) -> String {
    let first = raw.split(',').next().unwrap_or("").trim().trim_matches(|c| c == '"' || c == '\'');
    // RN's generic "monospace" is not a font name on macOS; GPUI would shape it with a proportional fallback.
    let generic = matches!(first.to_ascii_lowercase().as_str(), "monospace" | "ui-monospace" | "sans-serif-monospace");
    if first.is_empty() || (cfg!(target_os = "macos") && generic) { "Menlo".to_owned() } else { first.to_owned() }
}

impl Terminal {
    fn read(&mut self, props: &PaseoTerminalProps) {
        let frame = props.frame();
        let mut rows = Vec::with_capacity(frame.rows().len());
        let mut sources = Vec::with_capacity(frame.rows().len());
        for (index, encoded) in frame.rows().iter().enumerate() {
            let reused = (self.row_sources.get(index).map(String::as_str) == Some(encoded))
                .then(|| self.scene.rows.get(index).cloned())
                .flatten();
            rows.push(reused.unwrap_or_else(|| Rc::new(decode_row(encoded))));
            sources.push(encoded.to_owned());
        }
        let cursor = frame.cursor();
        let selection = frame.selection();
        let theme = props.theme();
        self.row_sources = sources;
        self.scene = Rc::new(Scene {
            columns: frame.columns().max(0) as u32,
            rows,
            cursor: (cursor.row >= 0 && cursor.col >= 0).then_some((cursor.row as u32, cursor.col as u32)),
            selection: (selection.start_row >= 0)
                .then_some(((selection.start_row, selection.start_col), (selection.end_row, selection.end_col))),
            background: argb(theme.background),
            cursor_color: argb(theme.cursor),
            selection_color: argb(theme.selection_background),
            family: first_family(props.font_family()),
            font_size: props.font_size().max(1.0),
        });
    }
}

impl PaseoTerminalSpec for Terminal {
    fn create(props: &PaseoTerminalProps, cx: &mut PaseoTerminalContext) -> Self {
        let mut terminal = Self {
            scene: Rc::new(Scene {
                columns: 0,
                rows: Vec::new(),
                cursor: None,
                selection: None,
                background: 0,
                cursor_color: 0,
                selection_color: 0,
                family: String::new(),
                font_size: 12.0,
            }),
            row_sources: Vec::new(),
            reported: Rc::new(Cell::new((0.0, 0.0))),
            cache: Rc::new(RefCell::new(Vec::new())),
            events: cx.event_sender(),
        };
        terminal.read(props);
        terminal
    }

    fn update(&mut self, props: &PaseoTerminalProps, _changed: PaseoTerminalChanged, _cx: &mut PaseoTerminalContext) {
        self.read(props);
    }

    fn render(&mut self, _props: &PaseoTerminalProps, _window: &mut Window, _cx: &mut PaseoTerminalContext) -> AnyElement {
        let scene = self.scene.clone();
        let reported = self.reported.clone();
        let cache = self.cache.clone();
        let events = self.events.clone();
        canvas(
            |_bounds, _window, _cx| (),
            move |bounds, _, window, cx| paint(&scene, &cache, &reported, &events, bounds, window, cx),
        )
        .size_full()
        .into_any_element()
    }
}

struct CellDraw {
    rect: frame::CellRect,
    foreground: u32,
    glyph: Option<char>,
    line: Option<ShapedLine>,
}

/// Everything about a row that survives between paints; rebuilt when its source row, the cursor
/// on it, the font or the cell size changes.
struct RowDraw {
    row: Rc<Row>,
    key: (Option<u32>, u32, String, u32, u32, u32, u32),
    cursor: Option<(f32, f32, f32, f32)>,
    cells: Vec<CellDraw>,
}

type RowCache = RefCell<Vec<Option<RowDraw>>>;

fn build_row(
    scene: &Scene,
    row: &Rc<Row>,
    index: u32,
    cell_w: f32,
    cell_h: f32,
    window: &mut Window,
) -> RowDraw {
    let text_system = window.text_system().clone();
    let base = font(SharedString::from(scene.family.clone()));
    let font_size = px(scene.font_size);
    let cursor_col = scene.cursor.filter(|&(r, _)| r == index).map(|(_, c)| c);
    let cursor = cursor_col.and_then(|c| frame::cursor_rect_in(row, index, c, scene.columns, cell_w, cell_h));
    let key = row_key(scene, cursor_col, cell_w, cell_h);
    let mut cells = Vec::new();
    for rect in layout_row(row, index, scene.columns, cell_w, cell_h) {
        let text = &row.text[rect.text_start..rect.text_end];
        let decorated = rect.flags & (frame::FLAG_UNDERLINE | frame::FLAG_STRIKETHROUGH) != 0;
        let mut chars = text.chars();
        let glyph = match (chars.next(), chars.next()) {
            (Some(c), None) if glyphs::lookup(c).is_some() => Some(c),
            _ => None,
        };
        let under_cursor = cursor.is_some()
            && cursor_col.is_some_and(|c| c >= rect.col && c < rect.col + rect.span.max(1));
        let mut foreground = if under_cursor && visible(scene.background) {
            scene.background
        } else if visible(rect.foreground) {
            rect.foreground
        } else {
            DEFAULT_FOREGROUND
        };
        if rect.flags & frame::FLAG_DIM != 0 {
            foreground = (foreground & 0x00ff_ffff) | ((((foreground >> 24) * 6) / 10) << 24);
        }
        let blank = text.trim().is_empty() && !decorated;
        let line = (glyph.is_none() && !blank).then(|| {
            let mut run_font = base.clone();
            if rect.flags & frame::FLAG_BOLD != 0 {
                run_font.weight = FontWeight::BOLD;
            }
            if rect.flags & frame::FLAG_ITALIC != 0 {
                run_font.style = FontStyle::Italic;
            }
            let shared = SharedString::from(text.to_owned());
            let run = TextRun {
                len: shared.len(),
                font: run_font,
                color: color(foreground),
                background_color: None,
                underline: (rect.flags & frame::FLAG_UNDERLINE != 0)
                    .then(|| UnderlineStyle { thickness: px(1.0), color: None, wavy: false }),
                strikethrough: (rect.flags & frame::FLAG_STRIKETHROUGH != 0)
                    .then(|| StrikethroughStyle { thickness: px(1.0), color: None }),
            };
            text_system.shape_line(shared, font_size, &[run], None)
        });
        cells.push(CellDraw { rect, foreground, glyph, line });
    }
    RowDraw { row: row.clone(), key, cursor, cells }
}

fn row_key(scene: &Scene, cursor_col: Option<u32>, cell_w: f32, cell_h: f32) -> (Option<u32>, u32, String, u32, u32, u32, u32) {
    (cursor_col, scene.background, scene.family.clone(), scene.font_size.to_bits(), cell_w.to_bits(), cell_h.to_bits(), scene.columns)
}

/// Snaps to the device pixel grid so neighbouring cells share an edge and a 1pt line stays crisp.
fn snap_edge(value: f32, scale: f32) -> f32 {
    (value * scale).round() / scale
}

fn snap_center(value: f32, scale: f32, odd_width: bool) -> f32 {
    if odd_width { ((value * scale).floor() + 0.5) / scale } else { (value * scale).round() / scale }
}

fn paint_glyph(window: &mut Window, glyph: glyphs::Glyph, rect: &frame::CellRect, origin: gpui::Point<gpui::Pixels>, foreground: u32) {
    let scale = window.scale_factor();
    let (ox, oy) = (f32::from(origin.x) + rect.x, f32::from(origin.y) + rect.y);
    let paint_color = color(foreground);
    match glyph {
        glyphs::Glyph::Rects(rects) => {
            for [x, y, w, h] in rects {
                let (x0, x1) = (snap_edge(ox + x * rect.width, scale), snap_edge(ox + (x + w) * rect.width, scale));
                let (y0, y1) = (snap_edge(oy + y * rect.height, scale), snap_edge(oy + (y + h) * rect.height, scale));
                window.paint_quad(fill(Bounds::new(point(px(x0), px(y0)), size(px(x1 - x0), px(y1 - y0))), paint_color));
            }
        }
        glyphs::Glyph::Path { commands, stroke } => {
            let odd = (stroke * scale).round() as i64 % 2 == 1;
            let map = |fx: f32, fy: f32| {
                let x = if fx == 0.0 || fx == 1.0 { snap_edge(ox + fx * rect.width, scale) } else { snap_center(ox + fx * rect.width, scale, odd) };
                let y = if fy == 0.0 || fy == 1.0 { snap_edge(oy + fy * rect.height, scale) } else { snap_center(oy + fy * rect.height, scale, odd) };
                point(px(x), px(y))
            };
            let mut builder = PathBuilder::stroke(px(stroke));
            let mut i = 0;
            while i < commands.len() {
                match commands[i] as i32 {
                    0 => { builder.move_to(map(commands[i + 1], commands[i + 2])); i += 3; }
                    1 => { builder.line_to(map(commands[i + 1], commands[i + 2])); i += 3; }
                    _ => { builder.curve_to(map(commands[i + 3], commands[i + 4]), map(commands[i + 1], commands[i + 2])); i += 5; }
                }
            }
            if let Ok(path) = builder.build() {
                window.paint_path(path, paint_color);
            }
        }
    }
}

fn paint(
    scene: &Scene,
    cache: &RowCache,
    reported: &Cell<(f32, f32)>,
    events: &PaseoTerminalEventSender,
    bounds: Bounds<gpui::Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let text_system = window.text_system().clone();
    let base = font(SharedString::from(scene.family.clone()));
    let font_size = px(scene.font_size);
    let font_id = text_system.resolve_font(&base);
    let cell_w = text_system.advance(font_id, font_size, 'M').map_or(scene.font_size * 0.6, |s| f32::from(s.width));
    let cell_h = (f32::from(text_system.ascent(font_id, font_size)) + f32::from(text_system.descent(font_id, font_size)).abs()).ceil();
    if reported.get() != (cell_w, cell_h) {
        reported.set((cell_w, cell_h));
        events.cell_metrics(OnCellMetrics { cell_width: cell_w, cell_height: cell_h });
    }

    let mut cache = cache.borrow_mut();
    cache.resize_with(scene.rows.len(), || None);
    for (index, row) in scene.rows.iter().enumerate() {
        let cursor_col = scene.cursor.filter(|&(r, _)| r == index as u32).map(|(_, c)| c);
        let key = row_key(scene, cursor_col, cell_w, cell_h);
        let fresh = cache[index].as_ref().is_some_and(|d| Rc::ptr_eq(&d.row, row) && d.key == key);
        if !fresh {
            cache[index] = Some(build_row(scene, row, index as u32, cell_w, cell_h, window));
        }
    }

    let origin = bounds.origin;
    let rect = |x: f32, y: f32, w: f32, h: f32| Bounds::new(point(origin.x + px(x), origin.y + px(y)), size(px(w), px(h)));
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        if visible(scene.background) {
            window.paint_quad(fill(bounds, color(scene.background)));
        }
        for draw in cache.iter().flatten() {
            for cell in &draw.cells {
                let cell = &cell.rect;
                let selected = scene
                    .selection
                    .is_some_and(|(start, end)| cell_selected(cell.row, cell.col, cell.span, start, end));
                if selected && visible(scene.selection_color) {
                    window.paint_quad(fill(rect(cell.x, cell.y, cell.width, cell.height), color(scene.selection_color)));
                } else if visible(cell.background) {
                    window.paint_quad(fill(rect(cell.x, cell.y, cell.width, cell.height), color(cell.background)));
                }
            }
            if let Some((x, y, w, h)) = draw.cursor {
                window.paint_quad(fill(rect(x, y, w, h), color(scene.cursor_color)));
            }
        }
        for draw in cache.iter().flatten() {
            for cell in &draw.cells {
                if let Some(glyph) = cell.glyph.and_then(glyphs::lookup) {
                    paint_glyph(window, glyph, &cell.rect, origin, cell.foreground);
                } else if let Some(line) = &cell.line {
                    let at = point(origin.x + px(cell.rect.x), origin.y + px(cell.rect.y));
                    let _ = line.paint(at, px(cell_h), TextAlign::Left, None, window, cx);
                }
            }
        }
    });
}

struct TerminalInput {
    shared: input::Shared,
    events: PaseoTerminalInputEventSender,
}

impl PaseoTerminalInputSpec for TerminalInput {
    fn create(_props: &PaseoTerminalInputProps, cx: &mut PaseoTerminalInputContext) -> Self {
        Self { shared: Rc::new(RefCell::new(None)), events: cx.event_sender() }
    }

    fn update(&mut self, _props: &PaseoTerminalInputProps, _changed: PaseoTerminalInputChanged, _cx: &mut PaseoTerminalInputContext) {}

    fn render(&mut self, _props: &PaseoTerminalInputProps, window: &mut Window, cx: &mut PaseoTerminalInputContext) -> AnyElement {
        match cx.host_mut().app() {
            Some(app) => input::element(&self.shared, &self.events, window, app).into_any_element(),
            None => div().size_full().into_any_element(),
        }
    }

    fn focus_input(&mut self, cx: &mut PaseoTerminalInputContext) {
        let (shared, events) = (self.shared.clone(), self.events.clone());
        cx.host_mut().with_window(|window, app| {
            let (handle, _) = input::ensure(&shared, &events, window, app);
            window.focus(&handle, app);
        });
    }

    fn blur_input(&mut self, cx: &mut PaseoTerminalInputContext) {
        cx.host_mut().with_window(|window, app| window.blur(app));
    }
}

pub fn rn_gpui_register() {
    register_component(paseo_terminal_input_component::<TerminalInput>());
    register_component(paseo_terminal_component::<Terminal>());
}
