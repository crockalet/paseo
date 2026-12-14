/* oxlint-disable react-perf/jsx-no-new-object-as-prop -- Static terminal frame scene. */
import React from "react";
import { AppRegistry, View } from "react-native";
import { PaseoTerminalView } from "../modules/paseo-terminal";

const BOLD = 1;
const ITALIC = 2;
const UNDERLINE = 4;
const STRIKE = 8;
const DIM = 16;
const FG = 0xffe5e5e5;

// A segment is [text, foreground, background, flags]. Wide characters take two columns.
function wide(ch) {
  return /[ᄀ-ᇿ가-힯一-鿿]|\p{Extended_Pictographic}/u.test(ch);
}

function row(segments, columns) {
  const cells = [];
  const styles = [];
  let text = "";
  let used = 0;
  for (const [segment, fg = FG, bg = 0, flags = 0] of segments) {
    let span = 0;
    for (const ch of segment) {
      const width = wide(ch) ? 2 : 1;
      cells.push(ch.length, width);
      text += ch;
      span += width;
    }
    used += span;
    styles.push(span, fg, bg, flags);
  }
  if (used < columns) {
    for (let i = used; i < columns; i += 1) {
      cells.push(1, 1);
      text += " ";
    }
    styles.push(columns - used, FG, 0, 0);
  }
  return { text, cells, styles };
}

const COLUMNS = 56;
const RED = 0xffff5f5f;
const GREEN = 0xff5fd75f;
const YELLOW = 0xffffd75f;
const BLUE = 0xff5fafff;
const MAGENTA = 0xffd787ff;
const CYAN = 0xff5fd7d7;

const rows = [
  row(
    [
      ["paseo", GREEN, 0, BOLD],
      [" on ", FG],
      ["gpui-terminal", CYAN],
      [" $ ", FG],
      ["ls -la", FG],
    ],
    COLUMNS,
  ),
  row(
    [
      ["drwxr-xr-x  ", FG],
      ["src", BLUE, 0, BOLD],
      ["   ", FG],
      ["README.md", FG],
      ["   ", FG],
      ["run.sh", GREEN, 0, BOLD],
    ],
    COLUMNS,
  ),
  row(
    [
      ["bold", FG, 0, BOLD],
      [" ", FG],
      ["italic", FG, 0, ITALIC],
      [" ", FG],
      ["underline", FG, 0, UNDERLINE],
      [" ", FG],
      ["strike", FG, 0, STRIKE],
      [" ", FG],
      ["dim", FG, 0, DIM],
    ],
    COLUMNS,
  ),
  row(
    [
      [" ERR ", 0xff000000, RED, BOLD],
      [" WARN ", 0xff000000, YELLOW],
      [" OK ", 0xff000000, GREEN],
      [" INFO ", 0xff000000, BLUE],
      [" ", FG],
      ["selected text", FG],
    ],
    COLUMNS,
  ),
  row([["┌────────────────┬──────────┐", MAGENTA]], COLUMNS),
  row(
    [
      ["│ ", MAGENTA],
      ["안녕하세요 世界", FG],
      [" │ ", MAGENTA],
      ["😀 emoji", FG],
      [" │", MAGENTA],
    ],
    COLUMNS,
  ),
  row([["└────────────────┴──────────┘", MAGENTA]], COLUMNS),
  row([["╭──────╮ ┏━━━┳━━━┓ ┌─┬─┐ ▀▄█▌▐ ▁▂▃▄▅▆▇█", CYAN]], COLUMNS),
  row([["│ ╭──╮ │ ┃   ┃   ┃ ├─┼─┤ ▖▗▘▝ ▚▞▙▛▜▟ ▉▊▋▍▎▏", CYAN]], COLUMNS),
  row(
    [
      ["╰──────╯ ┗━━━┻━━━┛ └─┴─┘ ", CYAN],
      ["████", GREEN],
      ["▒▒", RED, 0xff303030],
    ],
    COLUMNS,
  ),
  row(
    [
      ["abcdefghijklmnopqrstuvwxyz0123456789 ", FG],
      ["WWWWiiii", FG],
    ],
    COLUMNS,
  ),
  row(
    [
      ["$ ", GREEN],
      ["", FG],
    ],
    COLUMNS,
  ),
];

const frame = {
  columns: COLUMNS,
  rows,
  cursor: { row: 11, col: 2 },
  selection: { startRow: 3, startCol: 28, endRow: 3, endCol: 40 },
};

const THEME = { background: 0xff1e1e1e, cursor: 0xffcccccc, selectionBackground: 0xff264f78 };

const VIEW_STYLE = { width: 560, height: 240 };

function logMetrics(m) {
  console.log(`CELL_METRICS ${m.cellWidth}x${m.cellHeight}`);
}

function TerminalFixture() {
  return (
    <View style={{ flex: 1, backgroundColor: "#1e1e1e", padding: 16 }}>
      <PaseoTerminalView
        frame={frame}
        theme={THEME}
        fontFamily="Menlo"
        fontSize={14}
        onCellMetrics={logMetrics}
        style={VIEW_STYLE}
      />
    </View>
  );
}

AppRegistry.registerComponent("Paseo", () => TerminalFixture);
