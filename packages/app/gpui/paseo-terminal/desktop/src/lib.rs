//! Paints a `PaseoTerminalView` frame: one shaped line per cell at its column, so a cluster is
//! never split or drifted by the font's own advance (docs/terminal-rendering.md).

rn_gpui_module::include_specs!();
mod frame;

use std::cell::Cell;
use std::rc::Rc;

use frame::{cell_selected, cursor_rect, decode_row, layout_row, Row};
use gpui::{
    canvas, fill, font, point, px, rgba, size, AnyElement, App, Bounds, ContentMask, FontStyle,
    FontWeight, Hsla, IntoElement, SharedString, Styled, StrikethroughStyle, TextAlign, TextRun,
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
    if first.is_empty() { "Menlo".to_owned() } else { first.to_owned() }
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
        let events = self.events.clone();
        canvas(
            |_bounds, _window, _cx| (),
            move |bounds, _, window, cx| paint(&scene, &reported, &events, bounds, window, cx),
        )
        .size_full()
        .into_any_element()
    }
}

fn paint(
    scene: &Scene,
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

    let origin = bounds.origin;
    let rect = |x: f32, y: f32, w: f32, h: f32| Bounds::new(point(origin.x + px(x), origin.y + px(y)), size(px(w), px(h)));
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        if visible(scene.background) {
            window.paint_quad(fill(bounds, color(scene.background)));
        }
        let cursor_cell = scene.cursor;
        let mut cursor_drawn = false;
        let mut laid_out: Vec<Vec<frame::CellRect>> = Vec::with_capacity(scene.rows.len());
        for (index, row) in scene.rows.iter().enumerate() {
            laid_out.push(layout_row(row, index as u32, scene.columns, cell_w, cell_h));
        }
        for cells in &laid_out {
            for cell in cells {
                let selected = scene
                    .selection
                    .is_some_and(|(start, end)| cell_selected(cell.row, cell.col, cell.span, start, end));
                if selected && visible(scene.selection_color) {
                    window.paint_quad(fill(rect(cell.x, cell.y, cell.width, cell.height), color(scene.selection_color)));
                } else if visible(cell.background) {
                    window.paint_quad(fill(rect(cell.x, cell.y, cell.width, cell.height), color(cell.background)));
                }
            }
        }
        if let Some((row, col)) = cursor_cell {
            if let Some((x, y, w, h)) = cursor_rect(&scene.rows.iter().map(|r| (**r).clone()).collect::<Vec<_>>(), row, col, scene.columns, cell_w, cell_h) {
                window.paint_quad(fill(rect(x, y, w, h), color(scene.cursor_color)));
                cursor_drawn = true;
            }
        }
        for (row_index, cells) in laid_out.iter().enumerate() {
            let row = &scene.rows[row_index];
            for cell in cells {
                let text = &row.text[cell.text_start..cell.text_end];
                let decorated = cell.flags & (frame::FLAG_UNDERLINE | frame::FLAG_STRIKETHROUGH) != 0;
                if text.trim().is_empty() && !decorated {
                    continue;
                }
                let under_cursor = cursor_drawn
                    && cursor_cell.is_some_and(|(r, c)| r == cell.row && c >= cell.col && c < cell.col + cell.span.max(1));
                let mut foreground = if under_cursor && visible(scene.background) {
                    scene.background
                } else if visible(cell.foreground) {
                    cell.foreground
                } else {
                    DEFAULT_FOREGROUND
                };
                if cell.flags & frame::FLAG_DIM != 0 {
                    foreground = (foreground & 0x00ff_ffff) | ((((foreground >> 24) * 6) / 10) << 24);
                }
                let mut run_font = base.clone();
                if cell.flags & frame::FLAG_BOLD != 0 {
                    run_font.weight = FontWeight::BOLD;
                }
                if cell.flags & frame::FLAG_ITALIC != 0 {
                    run_font.style = FontStyle::Italic;
                }
                let shared = SharedString::from(text.to_owned());
                let run = TextRun {
                    len: shared.len(),
                    font: run_font,
                    color: color(foreground),
                    background_color: None,
                    underline: (cell.flags & frame::FLAG_UNDERLINE != 0)
                        .then(|| UnderlineStyle { thickness: px(1.0), color: None, wavy: false }),
                    strikethrough: (cell.flags & frame::FLAG_STRIKETHROUGH != 0)
                        .then(|| StrikethroughStyle { thickness: px(1.0), color: None }),
                };
                let line = text_system.shape_line(shared, font_size, &[run], None);
                let at = point(origin.x + px(cell.x), origin.y + px(cell.y));
                let _ = line.paint(at, px(cell_h), TextAlign::Left, None, window, cx);
            }
        }
    });
}

pub fn rn_gpui_register() {
    register_component(paseo_terminal_component::<Terminal>());
}
