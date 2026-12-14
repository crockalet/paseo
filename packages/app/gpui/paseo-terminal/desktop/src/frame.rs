//! Decodes the rows of a `PaseoTerminalView` frame and places each cell on the grid.
//! Pure data, no GPUI, so the placement is unit-testable.

pub const FLAG_BOLD: u32 = 1;
pub const FLAG_ITALIC: u32 = 2;
pub const FLAG_UNDERLINE: u32 = 4;
pub const FLAG_STRIKETHROUGH: u32 = 8;
pub const FLAG_DIM: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StyleSpan {
    pub columns: u32,
    pub foreground: u32,
    pub background: u32,
    pub flags: u32,
}

/// One decoded row: `cells` is `[utf16 length, column span]` pairs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub cells: Vec<(u32, u32)>,
    pub styles: Vec<StyleSpan>,
    pub text: String,
}

/// Where one cell sits, in pixels from the frame origin, and what it draws.
#[derive(Clone, Debug, PartialEq)]
pub struct CellRect {
    pub row: u32,
    pub col: u32,
    pub span: u32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Byte range of the cell's text in the row's `text`.
    pub text_start: usize,
    pub text_end: usize,
    pub foreground: u32,
    pub background: u32,
    pub flags: u32,
}

fn numbers(part: &str) -> Vec<f64> {
    if part.is_empty() {
        return Vec::new();
    }
    part.split(',').map(|n| n.parse().unwrap_or(0.0)).collect()
}

/// Decodes `cells;styles;text`. Only the first two `;` split, so text may hold any.
pub fn decode_row(encoded: &str) -> Row {
    let mut parts = encoded.splitn(3, ';');
    let cells = numbers(parts.next().unwrap_or(""))
        .chunks_exact(2)
        .map(|pair| (pair[0] as u32, pair[1] as u32))
        .collect();
    let styles = numbers(parts.next().unwrap_or(""))
        .chunks_exact(4)
        .map(|quad| StyleSpan {
            columns: quad[0] as u32,
            foreground: quad[1] as u64 as u32,
            background: quad[2] as u64 as u32,
            flags: quad[3] as u32,
        })
        .collect();
    Row {
        cells,
        styles,
        text: parts.next().unwrap_or("").to_owned(),
    }
}

/// Places every cell of `row`. A cell's text is sliced by UTF-16 length, as the encoder counts it.
pub fn layout_row(row: &Row, row_index: u32, columns: u32, cell_width: f32, cell_height: f32) -> Vec<CellRect> {
    let mut rects = Vec::with_capacity(row.cells.len());
    let mut chars = row.text.char_indices().peekable();
    let mut col = 0u32;
    let mut span_index = 0usize;
    let mut span_end = row.styles.first().map_or(0, |s| s.columns);
    for &(utf16_len, span) in &row.cells {
        if col >= columns {
            break;
        }
        let text_start = chars.peek().map_or(row.text.len(), |&(i, _)| i);
        let mut taken = 0u32;
        while taken < utf16_len {
            let Some((_, ch)) = chars.next() else { break };
            taken += ch.len_utf16() as u32;
        }
        let text_end = chars.peek().map_or(row.text.len(), |&(i, _)| i);
        while col >= span_end && span_index + 1 < row.styles.len() {
            span_index += 1;
            span_end += row.styles[span_index].columns;
        }
        let style = row.styles.get(span_index).copied().unwrap_or(StyleSpan {
            columns,
            foreground: 0,
            background: 0,
            flags: 0,
        });
        let visible = span.min(columns - col);
        rects.push(CellRect {
            row: row_index,
            col,
            span,
            x: col as f32 * cell_width,
            y: row_index as f32 * cell_height,
            width: visible as f32 * cell_width,
            height: cell_height,
            text_start,
            text_end,
            foreground: style.foreground,
            background: style.background,
            flags: style.flags,
        });
        col += span;
    }
    rects
}

/// The cursor block `(x, y, width, height)`: the whole cell the cursor column falls in.
#[cfg(test)]
pub fn cursor_rect(rows: &[Row], row: u32, col: u32, columns: u32, cell_width: f32, cell_height: f32) -> Option<(f32, f32, f32, f32)> {
    cursor_rect_in(rows.get(row as usize)?, row, col, columns, cell_width, cell_height)
}

pub fn cursor_rect_in(line: &Row, row: u32, col: u32, columns: u32, cell_width: f32, cell_height: f32) -> Option<(f32, f32, f32, f32)> {
    if col >= columns {
        return None;
    }
    let (mut start, mut span) = (col, 1);
    let mut at = 0u32;
    for &(_, s) in &line.cells {
        if col < at + s {
            (start, span) = (at, s);
            break;
        }
        at += s;
    }
    let width = span.min(columns - start);
    Some((start as f32 * cell_width, row as f32 * cell_height, width as f32 * cell_width, cell_height))
}

/// Whether a cell covering `col..col + span` on `row` is in the inclusive range `(start_row, start_col)..=(end_row, end_col)`.
pub fn cell_selected(row: u32, col: u32, span: u32, start: (i32, i32), end: (i32, i32)) -> bool {
    if start.0 < 0 {
        return false;
    }
    let last = (row as i64, (col + span.max(1) - 1) as i64);
    let first = (row as i64, col as i64);
    last >= (start.0 as i64, start.1 as i64) && first <= (end.0 as i64, end.1 as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Same row as frame-encoding.test.ts: 안 spans two columns, then a, ;, b, and a comma.
    const ROW: &str = "1,2,1,1,1,1,1,1,1,1;3,4293256677,0,0,3,4294901760,0,1;안a;b,";

    #[test]
    fn decodes_cells_styles_and_text_holding_separators() {
        let row = decode_row(ROW);
        assert_eq!(row.cells.len(), 5);
        assert_eq!(row.cells[0], (1, 2));
        assert_eq!(row.styles[1], StyleSpan { columns: 3, foreground: 0xffff0000, background: 0, flags: 1 });
        assert_eq!(row.text, "안a;b,");
    }

    #[test]
    fn places_each_cell_on_its_column() {
        let rects = layout_row(&decode_row(ROW), 2, 10, 8.0, 16.0);
        let places: Vec<(u32, u32, f32, f32, f32)> =
            rects.iter().map(|r| (r.col, r.span, r.x, r.y, r.width)).collect();
        assert_eq!(
            places,
            vec![(0, 2, 0.0, 32.0, 16.0), (2, 1, 16.0, 32.0, 8.0), (3, 1, 24.0, 32.0, 8.0), (4, 1, 32.0, 32.0, 8.0), (5, 1, 40.0, 32.0, 8.0)]
        );
        assert_eq!(&"안a;b,"[rects[0].text_start..rects[0].text_end], "안");
        assert_eq!(&"안a;b,"[rects[2].text_start..rects[2].text_end], ";");
    }

    #[test]
    fn style_spans_cover_columns_not_cells() {
        let rects = layout_row(&decode_row(ROW), 0, 10, 8.0, 16.0);
        // First span covers columns 0-2 (default colour), second covers 3-5 (red, bold).
        assert_eq!(rects[0].foreground, 0xffe5e5e5);
        assert_eq!(rects[1].foreground, 0xffe5e5e5);
        assert_eq!(rects[2].foreground, 0xffff0000);
        assert_eq!(rects[2].flags, FLAG_BOLD);
    }

    #[test]
    fn utf16_pairs_take_two_units_and_wide_cells_clip_at_the_frame_edge() {
        // 😀 is two UTF-16 units in one two-column cell, starting on the last column.
        let row = Row { cells: vec![(1, 1), (2, 2)], styles: vec![], text: "a😀".to_owned() };
        let rects = layout_row(&row, 0, 2, 10.0, 20.0);
        assert_eq!(rects[1].width, 10.0);
        assert_eq!(&row.text[rects[1].text_start..rects[1].text_end], "😀");
    }

    #[test]
    fn cursor_covers_a_wide_cell() {
        let rows = vec![decode_row(ROW)];
        assert_eq!(cursor_rect(&rows, 0, 1, 10, 8.0, 16.0), Some((0.0, 0.0, 16.0, 16.0)));
        assert_eq!(cursor_rect(&rows, 0, 3, 10, 8.0, 16.0), Some((24.0, 0.0, 8.0, 16.0)));
    }

    #[test]
    fn selection_is_row_major_and_any_column_of_a_wide_cell_counts() {
        assert!(cell_selected(1, 4, 1, (1, 2), (1, 6)));
        assert!(!cell_selected(1, 7, 1, (1, 2), (1, 6)));
        assert!(cell_selected(2, 0, 1, (1, 5), (3, 1)));
        assert!(cell_selected(1, 4, 2, (1, 5), (1, 9)));
        assert!(!cell_selected(0, 0, 1, (-1, -1), (-1, -1)));
    }
}
