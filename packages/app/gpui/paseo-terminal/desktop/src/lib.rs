//! Paints a `PaseoTerminalView` frame: one shaped line per cell at its column, so a cluster is
//! never split or drifted by the font's own advance (docs/terminal-rendering.md).

rn_gpui_module::include_specs!();
mod frame;
mod glyphs;
mod input;
mod keys;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use frame::{cell_selected, decode_row, layout_row, Row};
use gpui::{
    canvas, div, fill, font, point, px, rgba, size, AnyElement, App, Bounds, ContentMask, Font, HitboxBehavior, ScrollDelta, ScrollEvent, DispatchPhase,
    FontFallbacks, FontStyle, FontWeight, Hsla, IntoElement, PathBuilder, ShapedLine, SharedString, Styled, StrikethroughStyle, TextAlign, TextRun,
    UnderlineStyle, Window,
};
use react_native_gpui::host_component::register_component;

const DEFAULT_FOREGROUND: u32 = 0xffe5_e5e5;

struct Scene {
    columns: u32,
    rows: Vec<Rc<Row>>,
    cursor: Option<(u32, u32)>,
    /// The cursor cell even while the program hides it; the IME anchors on it.
    ime_cursor: Option<(u32, u32)>,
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

/// The families a font stack such as `"JetBrains Mono", "Menlo", monospace` resolves to on this machine.
pub struct FontChoice {
    primary: String,
    /// Installed families after the primary one, tried for glyphs it lacks.
    fallbacks: Vec<String>,
    /// A Nerd Font or symbols font; private-use glyphs are shaped with it.
    symbols: Option<String>,
}

impl FontChoice {
    fn font(&self) -> Font {
        let mut font = font(SharedString::from(self.primary.clone()));
        if !self.fallbacks.is_empty() {
            font.fallbacks = Some(FontFallbacks::from_fonts(self.fallbacks.clone()));
        }
        font
    }

    fn symbols_font(&self) -> Option<Font> {
        self.symbols.as_ref().map(|name| font(SharedString::from(name.clone())))
    }
}

fn strip_quotes(entry: &str) -> &str {
    entry.trim().trim_matches(|c| c == '"' || c == '\'')
}

fn is_generic_monospace(name: &str) -> bool {
    matches!(name.to_ascii_lowercase().as_str(), "monospace" | "ui-monospace" | "sans-serif-monospace")
}

fn looks_like_symbols_font(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("nerd font") || lower.ends_with(" nf") || lower.contains(" nfm") || lower.starts_with("symbols nerd")
}

/// Pure so it can be tested: `installed` is the platform's family list.
pub fn choose_fonts(raw: &str, installed: &[String]) -> FontChoice {
    let find = |wanted: &str| installed.iter().find(|name| name.eq_ignore_ascii_case(wanted)).cloned();
    let mut stack: Vec<String> = Vec::new();
    for entry in raw.split(',').map(strip_quotes).filter(|e| !e.is_empty()) {
        // RN's generic "monospace" is not a font name on macOS; GPUI would shape it with a proportional fallback.
        let name = if cfg!(target_os = "macos") && is_generic_monospace(entry) { "Menlo" } else { entry };
        if let Some(found) = find(name) {
            if !stack.contains(&found) {
                stack.push(found);
            }
        }
    }
    let primary = if stack.is_empty() { "Menlo".to_owned() } else { stack.remove(0) };
    // A dedicated symbols font is narrower in scope than a patched text font, so prefer it for private-use glyphs.
    let symbols = ["Symbols Nerd Font Mono", "Symbols Nerd Font"]
        .iter()
        .find_map(|name| find(name))
        .or_else(|| stack.iter().find(|name| looks_like_symbols_font(name)).cloned())
        .or_else(|| looks_like_symbols_font(&primary).then(|| primary.clone()))
        .or_else(|| installed.iter().filter(|name| looks_like_symbols_font(name)).min_by_key(|name| (!name.to_ascii_lowercase().contains("font mono"), name.len())).cloned());
    let mut fallbacks = stack;
    if let Some(symbols) = &symbols {
        if *symbols != primary && !fallbacks.contains(symbols) {
            fallbacks.push(symbols.clone());
        }
    }
    FontChoice { primary, fallbacks, symbols }
}

thread_local! {
    static FONT_CHOICES: RefCell<HashMap<String, Rc<FontChoice>>> = RefCell::new(HashMap::new());
}

fn fonts_for(raw: &str, window: &Window) -> Rc<FontChoice> {
    FONT_CHOICES.with(|choices| {
        if let Some(found) = choices.borrow().get(raw) {
            return found.clone();
        }
        let choice = Rc::new(choose_fonts(raw, &window.text_system().all_font_names()));
        choices.borrow_mut().insert(raw.to_owned(), choice.clone());
        choice
    })
}

fn is_private_use(c: char) -> bool {
    matches!(c, '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..='\u{FFFFD}' | '\u{100000}'..='\u{10FFFD}')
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
        let ime_cursor = frame.ime_cursor();
        let selection = frame.selection();
        let theme = props.theme();
        self.row_sources = sources;
        self.scene = Rc::new(Scene {
            columns: frame.columns().max(0) as u32,
            rows,
            cursor: (cursor.row >= 0 && cursor.col >= 0).then_some((cursor.row as u32, cursor.col as u32)),
            ime_cursor: (ime_cursor.row >= 0 && ime_cursor.col >= 0).then_some((ime_cursor.row as u32, ime_cursor.col as u32)),
            selection: (selection.start_row >= 0)
                .then_some(((selection.start_row, selection.start_col), (selection.end_row, selection.end_col))),
            background: argb(theme.background),
            cursor_color: argb(theme.cursor),
            selection_color: argb(theme.selection_background),
            family: props.font_family().to_owned(),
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
                ime_cursor: None,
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
            |bounds, window, _cx| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, cx| paint(&scene, &cache, &reported, &events, bounds, hitbox, window, cx),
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
    let choice = fonts_for(&scene.family, window);
    let base = choice.font();
    let symbols = choice.symbols_font();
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
            let mut run_font = match &symbols {
                Some(symbols) if text.chars().any(is_private_use) => symbols.clone(),
                _ => base.clone(),
            };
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

/// The renderer's own wheel path picks the last-painted node, which is an app-wide overlay host, so the grid listens itself.
/// `is_hovered_at` honours later `BlockMouse` hitboxes, so menus and dialogs above the grid still win.
fn install_wheel(events: &PaseoTerminalEventSender, bounds: Bounds<gpui::Pixels>, hitbox: gpui::Hitbox, window: &mut Window) {
    let events = events.clone();
    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.is_hovered_at(event.position, window) {
            return;
        }
        let (dx, dy, mode) = match event.delta {
            ScrollDelta::Pixels(delta) => (f32::from(delta.x), f32::from(delta.y), 0),
            ScrollDelta::Lines(delta) => (delta.x, delta.y, 1),
        };
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        let local = event.position - bounds.origin;
        // GPUI's positive y moves content down (toward older output); DOM's deltaY is the opposite.
        events.terminal_wheel(OnTerminalWheel {
            delta_x: -dx,
            delta_y: -dy,
            delta_mode: mode,
            x: f32::from(local.x),
            y: f32::from(local.y),
            shift: event.modifiers.shift,
            alt: event.modifiers.alt,
            ctrl: event.modifiers.control,
        });
        cx.stop_propagation();
    });
}

fn paint(
    scene: &Scene,
    cache: &RowCache,
    reported: &Cell<(f32, f32)>,
    events: &PaseoTerminalEventSender,
    bounds: Bounds<gpui::Pixels>,
    hitbox: gpui::Hitbox,
    window: &mut Window,
    cx: &mut App,
) {
    let text_system = window.text_system().clone();
    let base = fonts_for(&scene.family, window).font();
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

    install_wheel(events, bounds, hitbox, window);
    let origin = bounds.origin;
    let rect = |x: f32, y: f32, w: f32, h: f32| Bounds::new(point(origin.x + px(x), origin.y + px(y)), size(px(w), px(h)));
    let origin_key = input::origin_key(&bounds);
    let cursor_cell = scene.ime_cursor.or(scene.cursor).map(|(row, col)| rect(col as f32 * cell_w, row as f32 * cell_h, cell_w, cell_h));
    input::publish_cursor(origin_key, cursor_cell);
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
        if let (Some(cell), Some(marked)) = (cursor_cell, input::marked_text(origin_key)) {
            let cells: f32 = marked.chars().map(|c| if c.is_ascii() { 1.0 } else { 2.0 }).sum();
            window.paint_quad(fill(Bounds::new(cell.origin, size(px(cells * cell_w), px(cell_h))), color(scene.background)));
            let shared = SharedString::from(marked);
            let run = TextRun {
                len: shared.len(),
                font: base.clone(),
                color: color(DEFAULT_FOREGROUND),
                background_color: None,
                underline: Some(UnderlineStyle { thickness: px(1.0), color: None, wavy: false }),
                strikethrough: None,
            };
            let line = text_system.shape_line(shared, font_size, &[run], None);
            let _ = line.paint(cell.origin, px(cell_h), TextAlign::Left, None, window, cx);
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
        let shared = self.shared.clone();
        cx.host_mut().with_window(|window, app| {
            let owns_focus = shared.borrow().as_ref().is_some_and(|focus| focus.handle.is_focused(window));
            if owns_focus {
                window.blur(app);
            }
        });
    }
}

pub fn rn_gpui_register() {
    register_component(paseo_terminal_input_component::<TerminalInput>());
    register_component(paseo_terminal_component::<Terminal>());
}

#[cfg(test)]
mod tests {
    use super::choose_fonts;

    fn installed(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn takes_the_first_installed_family_of_the_stack() {
        let choice = choose_fonts("\"JetBrains Mono\", 'Fira Code', Menlo, monospace", &installed(&["Fira Code", "Menlo"]));
        assert_eq!(choice.primary, "Fira Code");
        assert!(choice.fallbacks.contains(&"Menlo".to_owned()));
    }

    #[test]
    fn falls_back_to_menlo_when_nothing_in_the_stack_is_installed() {
        let choice = choose_fonts("Nope, Other", &installed(&["Menlo"]));
        assert_eq!(choice.primary, "Menlo");
    }

    #[test]
    fn finds_a_nerd_font_for_private_use_glyphs() {
        let all = installed(&["Menlo", "JetBrainsMono Nerd Font", "JetBrainsMono Nerd Font Mono"]);
        let choice = choose_fonts("Menlo, monospace", &all);
        assert_eq!(choice.symbols.as_deref(), Some("JetBrainsMono Nerd Font Mono"));
        assert!(choice.fallbacks.contains(&"JetBrainsMono Nerd Font Mono".to_owned()));
    }

    #[test]
    fn prefers_a_symbols_only_font() {
        let all = installed(&["Menlo", "Symbols Nerd Font Mono", "JetBrainsMono Nerd Font Mono"]);
        assert_eq!(choose_fonts("Menlo", &all).symbols.as_deref(), Some("Symbols Nerd Font Mono"));
    }

    #[test]
    fn has_no_symbols_font_when_none_is_installed() {
        assert_eq!(choose_fonts("Menlo", &installed(&["Menlo"])).symbols, None);
    }
}
