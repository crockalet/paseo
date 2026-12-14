import type { TerminalGridCellMetrics } from "./terminal-grid-metrics";
import type { TerminalBufferCoordinate, TerminalSelectionViewport } from "./terminal-selection";

// Desktop mouse behaviour for the native grid, modelled on xterm.js: a program that asks for mouse
// reports gets them (shift bypasses), the alternate screen turns the wheel into arrow keys, and
// everything else selects text or scrolls the scrollback.

export type TerminalMouseProtocol = "none" | "x10" | "vt200" | "drag" | "any";

export interface TerminalMouseModeState {
  protocol: TerminalMouseProtocol;
  sgr: boolean;
  alternateScreen: boolean;
  applicationCursorKeys: boolean;
}

export interface TerminalPointerModifiers {
  shift?: boolean;
  alt?: boolean;
  ctrl?: boolean;
}

type MouseAction = "press" | "release" | "move" | "wheelUp" | "wheelDown";

const CLICK_INTERVAL_MS = 500;
const CLICK_TOLERANCE_PX = 4;
const DRAG_TOLERANCE_PX = 3;
const EDGE_SCROLL_MS = 60;
const MAX_WHEEL_ROWS = 40;

function reportAllowed(protocol: TerminalMouseProtocol, action: MouseAction): boolean {
  if (protocol === "none") return false;
  if (protocol === "x10") return action === "press";
  if (action === "move") return protocol === "drag" || protocol === "any";
  return true;
}

function reportCode(input: {
  protocol: TerminalMouseProtocol;
  action: MouseAction;
  button: number;
  modifiers: TerminalPointerModifiers;
}): number {
  let code = input.button;
  if (input.action === "wheelUp") code = 64;
  else if (input.action === "wheelDown") code = 65;
  if (input.protocol !== "x10") {
    if (input.modifiers.shift) code += 4;
    if (input.modifiers.alt) code += 8;
    if (input.modifiers.ctrl) code += 16;
  }
  if (input.action === "move") code += 32;
  return code;
}

export function encodeTerminalMouseReport(input: {
  state: TerminalMouseModeState;
  action: MouseAction;
  button?: 0 | 1 | 2;
  col: number;
  row: number;
  modifiers?: TerminalPointerModifiers;
}): string | null {
  const { state, action } = input;
  if (!reportAllowed(state.protocol, action)) return null;
  const code = reportCode({
    protocol: state.protocol,
    action,
    button: input.button ?? 0,
    modifiers: input.modifiers ?? {},
  });
  const col = Math.max(0, Math.floor(input.col)) + 1;
  const row = Math.max(0, Math.floor(input.row)) + 1;
  if (state.sgr) {
    return `\x1b[<${code};${col};${row}${action === "release" ? "m" : "M"}`;
  }
  const encoded = action === "release" ? (code & ~3) | 3 : code;
  // The daemon takes input as UTF-8 text, so a byte above 127 would arrive as two. xterm sends
  // it as a binary event, which this transport has no way to carry; drop the report instead.
  if (32 + encoded > 127 || 32 + col > 127 || 32 + row > 127) return null;
  return `\x1b[M${String.fromCharCode(32 + encoded, 32 + col, 32 + row)}`;
}

export interface TerminalPointerPoint {
  x: number;
  y: number;
}

export interface TerminalDesktopPointerPorts {
  getGeometry(): { viewport: TerminalSelectionViewport; metrics: TerminalGridCellMetrics } | null;
  getModeState(): TerminalMouseModeState;
  onFocus(): void;
  onSelectionClear(): void;
  onSelectionStart(coordinate: TerminalBufferCoordinate, kind: "char" | "word" | "line"): void;
  onSelectionExtend(coordinate: TerminalBufferCoordinate): void;
  onScroll(direction: "up" | "down", rows: number): void;
  send(data: string): void;
  /** True while a menu or dialog is open over the app; the wheel then belongs to it. */
  isCovered?(): boolean;
  now(): number;
  schedule(callback: () => void, delay: number): number;
  cancel(timer: number): void;
}

export interface TerminalWheelInput {
  point: TerminalPointerPoint;
  deltaY: number;
  deltaMode: 0 | 1;
  modifiers?: TerminalPointerModifiers;
}

export function createTerminalDesktopPointer(ports: TerminalDesktopPointerPorts) {
  let lastPress: { time: number; point: TerminalPointerPoint; count: number } | null = null;
  let press: {
    start: TerminalPointerPoint;
    point: TerminalPointerPoint;
    count: number;
    anchor: TerminalBufferCoordinate | null;
    reported: boolean;
    dragging: boolean;
    lastReportedCell: string | null;
    modifiers: TerminalPointerModifiers;
  } | null = null;
  let timer: number | null = null;
  let wheelRemainder = 0;

  function stopTimer() {
    if (timer !== null) ports.cancel(timer);
    timer = null;
  }

  function cellAt(point: TerminalPointerPoint, clamp: boolean): TerminalBufferCoordinate | null {
    const geometry = ports.getGeometry();
    if (!geometry) return null;
    const { viewport, metrics } = geometry;
    const col = Math.floor(point.x / metrics.cellWidth);
    const row = Math.floor(point.y / metrics.cellHeight);
    if (!clamp && (col < 0 || col >= viewport.cols || row < 0 || row >= viewport.rows)) return null;
    return {
      row: viewport.firstRow + Math.max(0, Math.min(viewport.rows - 1, row)),
      col: Math.max(0, Math.min(viewport.cols - 1, col)),
    };
  }

  function relativeCell(point: TerminalPointerPoint): { col: number; row: number } | null {
    const geometry = ports.getGeometry();
    if (!geometry) return null;
    const { viewport, metrics } = geometry;
    return {
      col: Math.max(0, Math.min(viewport.cols - 1, Math.floor(point.x / metrics.cellWidth))),
      row: Math.max(0, Math.min(viewport.rows - 1, Math.floor(point.y / metrics.cellHeight))),
    };
  }

  function report(
    action: MouseAction,
    point: TerminalPointerPoint,
    modifiers: TerminalPointerModifiers,
  ): void {
    const cell = relativeCell(point);
    if (!cell) return;
    const data = encodeTerminalMouseReport({
      state: ports.getModeState(),
      action,
      button: 0,
      col: cell.col,
      row: cell.row,
      modifiers,
    });
    if (data) ports.send(data);
  }

  function extendTo(point: TerminalPointerPoint) {
    const cell = cellAt(point, true);
    if (cell) ports.onSelectionExtend(cell);
  }

  function edgeTick() {
    timer = null;
    const geometry = ports.getGeometry();
    if (!press || !press.dragging || !geometry) return;
    const height = geometry.viewport.rows * geometry.metrics.cellHeight;
    const y = press.point.y;
    if (y < 0) ports.onScroll("up", 1);
    else if (y > height) ports.onScroll("down", 1);
    else return;
    extendTo(press.point);
    if (press) timer = ports.schedule(edgeTick, EDGE_SCROLL_MS);
  }

  // A program that saw the press must also see the release, or it stays in a drag.
  function endPress(point?: TerminalPointerPoint) {
    stopTimer();
    if (press?.reported && ports.getModeState().protocol !== "x10") {
      report("release", point ?? press.point, press.modifiers);
    }
    press = null;
  }

  function consumeWheel(input: TerminalWheelInput, cellHeight: number, toProgram: boolean): number {
    const lineMode = input.deltaMode === 1;
    let delta = lineMode ? input.deltaY : input.deltaY / Math.max(1, cellHeight);
    // xterm.js MouseService damps small trackpad deltas that go to a program.
    if (toProgram && !lineMode && Math.abs(input.deltaY) < 50) delta *= 0.3;
    wheelRemainder += delta;
    const rows = Math.trunc(wheelRemainder);
    wheelRemainder -= rows;
    if (lineMode && rows === 0 && input.deltaY !== 0) {
      wheelRemainder = 0;
      return input.deltaY > 0 ? 1 : -1;
    }
    return rows;
  }

  return {
    press(point: TerminalPointerPoint, modifiers: TerminalPointerModifiers = {}) {
      stopTimer();
      ports.onFocus();
      const mode = ports.getModeState();
      if (mode.protocol !== "none" && !modifiers.shift) {
        press = {
          start: point,
          point,
          count: 1,
          anchor: null,
          reported: true,
          dragging: false,
          lastReportedCell: null,
          modifiers,
        };
        report("press", point, modifiers);
        return;
      }
      const now = ports.now();
      const repeated =
        lastPress !== null &&
        now - lastPress.time <= CLICK_INTERVAL_MS &&
        Math.hypot(point.x - lastPress.point.x, point.y - lastPress.point.y) <= CLICK_TOLERANCE_PX;
      let count = 1;
      if (repeated && lastPress && lastPress.count < 3) count = lastPress.count + 1;
      lastPress = { time: now, point, count };
      const anchor = cellAt(point, false);
      press = {
        start: point,
        point,
        count,
        anchor,
        reported: false,
        dragging: false,
        lastReportedCell: null,
        modifiers,
      };
      ports.onSelectionClear();
      if (!anchor) return;
      if (count === 2) ports.onSelectionStart(anchor, "word");
      else if (count === 3) ports.onSelectionStart(anchor, "line");
    },

    move(point: TerminalPointerPoint) {
      if (!press) return;
      press.point = point;
      if (press.reported) {
        const mode = ports.getModeState();
        if (mode.protocol !== "drag" && mode.protocol !== "any") return;
        const cell = relativeCell(point);
        const key = cell ? `${cell.col},${cell.row}` : null;
        if (key === press.lastReportedCell) return;
        press.lastReportedCell = key;
        report("move", point, press.modifiers);
        return;
      }
      if (press.count !== 1 || !press.anchor) return;
      if (!press.dragging) {
        const moved = Math.hypot(point.x - press.start.x, point.y - press.start.y);
        if (moved <= DRAG_TOLERANCE_PX) return;
        press.dragging = true;
        ports.onSelectionStart(press.anchor, "char");
      }
      extendTo(point);
      stopTimer();
      timer = ports.schedule(edgeTick, EDGE_SCROLL_MS);
    },

    release(point?: TerminalPointerPoint) {
      endPress(point);
    },

    cancel() {
      endPress();
    },

    // xterm.js drops the selection on any user input (SelectionService onUserInput).
    userInput() {
      endPress();
      ports.onSelectionClear();
    },

    /** Stops the edge-scroll timer and forgets a held press; call when the view goes away. */
    dispose() {
      stopTimer();
      press = null;
    },

    wheel(input: TerminalWheelInput): boolean {
      const geometry = ports.getGeometry();
      if (!geometry || ports.isCovered?.()) return false;
      const mode = ports.getModeState();
      const reporting = mode.protocol !== "none" && !input.modifiers?.shift;
      const toProgram = reporting || mode.alternateScreen;
      const rows = consumeWheel(input, geometry.metrics.cellHeight, toProgram);
      if (rows === 0) return true;
      const towardOlder = rows < 0;
      // A program gets one report or arrow per event that crosses a row, as in xterm.js.
      if (reporting) {
        report(towardOlder ? "wheelUp" : "wheelDown", input.point, input.modifiers ?? {});
        return true;
      }
      if (mode.alternateScreen) {
        ports.send(`${mode.applicationCursorKeys ? "\x1bO" : "\x1b["}${towardOlder ? "A" : "B"}`);
        return true;
      }
      const count = Math.min(MAX_WHEEL_ROWS, Math.abs(rows));
      ports.onScroll(towardOlder ? "up" : "down", count);
      return true;
    },
  };
}
