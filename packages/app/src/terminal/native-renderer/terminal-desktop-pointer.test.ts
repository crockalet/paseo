import { describe, expect, it } from "vitest";
import {
  createTerminalDesktopPointer,
  encodeTerminalMouseReport,
  type TerminalDesktopPointerPorts,
  type TerminalMouseModeState,
} from "./terminal-desktop-pointer";

const plain: TerminalMouseModeState = {
  protocol: "none",
  sgr: false,
  alternateScreen: false,
  applicationCursorKeys: false,
};

function harness(mode: Partial<TerminalMouseModeState> = {}, covered = false) {
  const log: string[] = [];
  const cancelled = { count: 0 };
  let clock = 1000;
  let state = { ...plain, ...mode };
  const ports: TerminalDesktopPointerPorts = {
    getGeometry: () => ({
      viewport: { firstRow: 100, rows: 10, cols: 20 },
      metrics: { cellWidth: 10, cellHeight: 20 },
    }),
    getModeState: () => state,
    onFocus: () => log.push("focus"),
    onSelectionClear: () => log.push("clear"),
    onSelectionStart: (c, kind) => log.push(`start ${kind} ${c.row},${c.col}`),
    onSelectionExtend: (c) => log.push(`extend ${c.row},${c.col}`),
    onScroll: (d, n) => log.push(`scroll ${d} ${n}`),
    send: (data) => log.push(`send ${JSON.stringify(data)}`),
    isCovered: () => covered,
    now: () => clock,
    schedule: () => 1,
    cancel: () => {
      cancelled.count += 1;
    },
  };
  return {
    log,
    cancelled,
    pointer: createTerminalDesktopPointer(ports),
    tick: (ms: number) => (clock += ms),
    setMode: (next: Partial<TerminalMouseModeState>) => (state = { ...state, ...next }),
  };
}

describe("encodeTerminalMouseReport", () => {
  it("uses the default encoding and the SGR encoding", () => {
    const base = { action: "press" as const, button: 0 as const, col: 4, row: 2 };
    expect(encodeTerminalMouseReport({ ...base, state: { ...plain, protocol: "vt200" } })).toBe(
      "\x1b[M" + String.fromCharCode(32, 37, 35),
    );
    expect(
      encodeTerminalMouseReport({ ...base, state: { ...plain, protocol: "vt200", sgr: true } }),
    ).toBe("\x1b[<0;5;3M");
    expect(
      encodeTerminalMouseReport({
        ...base,
        action: "release",
        state: { ...plain, protocol: "vt200", sgr: true },
      }),
    ).toBe("\x1b[<0;5;3m");
  });

  it("limits what each protocol reports", () => {
    const at = { col: 0, row: 0 };
    expect(encodeTerminalMouseReport({ ...at, action: "press", state: plain })).toBeNull();
    expect(
      encodeTerminalMouseReport({ ...at, action: "release", state: { ...plain, protocol: "x10" } }),
    ).toBeNull();
    expect(
      encodeTerminalMouseReport({ ...at, action: "move", state: { ...plain, protocol: "vt200" } }),
    ).toBeNull();
    expect(
      encodeTerminalMouseReport({
        ...at,
        action: "move",
        button: 0,
        state: { ...plain, protocol: "drag", sgr: true },
      }),
    ).toBe("\x1b[<32;1;1M");
    expect(
      encodeTerminalMouseReport({
        ...at,
        action: "wheelDown",
        state: { ...plain, protocol: "any", sgr: true },
        modifiers: { ctrl: true },
      }),
    ).toBe("\x1b[<81;1;1M");
  });

  it("drops default-encoding reports that would need a byte above 127", () => {
    const state = { ...plain, protocol: "vt200" as const };
    expect(encodeTerminalMouseReport({ action: "press", col: 94, row: 0, state })).not.toBeNull();
    expect(encodeTerminalMouseReport({ action: "press", col: 95, row: 0, state })).toBeNull();
    expect(encodeTerminalMouseReport({ action: "press", col: 0, row: 95, state })).toBeNull();
    // The largest code (wheel with every modifier) still fits.
    expect(
      encodeTerminalMouseReport({
        action: "wheelUp",
        col: 0,
        row: 0,
        state,
        modifiers: { shift: true, alt: true, ctrl: true },
      }),
    ).toBe("\x1b[M" + String.fromCharCode(124, 33, 33));
    expect(
      encodeTerminalMouseReport({
        action: "wheelUp",
        col: 0,
        row: 0,
        state: { ...state, sgr: true },
        modifiers: { shift: true, alt: true, ctrl: true },
      }),
    ).toBe("\x1b[<92;1;1M");
  });

  it("drops cells past the default encoding's range", () => {
    expect(
      encodeTerminalMouseReport({
        action: "press",
        col: 300,
        row: 0,
        state: { ...plain, protocol: "vt200" },
      }),
    ).toBeNull();
  });
});

describe("desktop pointer", () => {
  it("focuses and clears on a plain click", () => {
    const { pointer, log } = harness();
    pointer.press({ x: 15, y: 25 });
    pointer.release();
    expect(log).toEqual(["focus", "clear"]);
  });

  it("selects by dragging past the tolerance", () => {
    const { pointer, log } = harness();
    pointer.press({ x: 15, y: 25 });
    pointer.move({ x: 16, y: 25 });
    expect(log).toEqual(["focus", "clear"]);
    pointer.move({ x: 55, y: 45 });
    pointer.release();
    expect(log.slice(2)).toEqual(["start char 101,1", "extend 102,5"]);
  });

  it("clamps a drag outside the grid", () => {
    const { pointer, log } = harness();
    pointer.press({ x: 15, y: 25 });
    pointer.move({ x: 999, y: -50 });
    expect(log.at(-1)).toBe("extend 100,19");
  });

  it("selects a word on double click and a line on triple click", () => {
    const { pointer, log, tick } = harness();
    pointer.press({ x: 15, y: 25 });
    pointer.release();
    tick(200);
    pointer.press({ x: 16, y: 25 });
    pointer.release();
    tick(200);
    pointer.press({ x: 16, y: 25 });
    pointer.release();
    expect(log.filter((entry) => entry.startsWith("start"))).toEqual([
      "start word 101,1",
      "start line 101,1",
    ]);
    tick(200);
    pointer.press({ x: 16, y: 25 });
    expect(log.at(-1)).toBe("clear");
  });

  it("does not count slow or distant clicks as double", () => {
    const { pointer, log, tick } = harness();
    pointer.press({ x: 15, y: 25 });
    tick(900);
    pointer.press({ x: 15, y: 25 });
    tick(100);
    pointer.press({ x: 150, y: 25 });
    expect(log.filter((entry) => entry.startsWith("start"))).toEqual([]);
  });

  it("reports to a program that asks, and lets shift select", () => {
    const { pointer, log } = harness({ protocol: "drag", sgr: true });
    pointer.press({ x: 15, y: 25 });
    pointer.move({ x: 35, y: 25 });
    pointer.move({ x: 36, y: 26 });
    pointer.release({ x: 36, y: 26 });
    expect(log).toEqual([
      "focus",
      'send "\\u001b[<0;2;2M"',
      'send "\\u001b[<32;4;2M"',
      'send "\\u001b[<0;4;2m"',
    ]);
    log.length = 0;
    pointer.press({ x: 15, y: 25 }, { shift: true });
    pointer.move({ x: 80, y: 25 });
    expect(log.some((entry) => entry.startsWith("start char"))).toBe(true);
  });

  it("scrolls the scrollback with the wheel", () => {
    const { pointer, log } = harness();
    pointer.wheel({ point: { x: 0, y: 0 }, deltaY: -40, deltaMode: 0 });
    pointer.wheel({ point: { x: 0, y: 0 }, deltaY: 10, deltaMode: 0 });
    pointer.wheel({ point: { x: 0, y: 0 }, deltaY: 10, deltaMode: 0 });
    pointer.wheel({ point: { x: 0, y: 0 }, deltaY: 1, deltaMode: 1 });
    expect(log).toEqual(["scroll up 2", "scroll down 1", "scroll down 1"]);
  });

  it("turns the wheel into arrow keys on the alternate screen", () => {
    const { pointer, log, setMode } = harness({ alternateScreen: true });
    pointer.wheel({ point: { x: 0, y: 0 }, deltaY: -3, deltaMode: 1 });
    setMode({ applicationCursorKeys: true });
    pointer.wheel({ point: { x: 0, y: 0 }, deltaY: 2, deltaMode: 1 });
    expect(log).toEqual([`send ${JSON.stringify("\x1b[A")}`, `send ${JSON.stringify("\x1bOB")}`]);
  });

  it("reports the wheel when mouse tracking is on, even on the alternate screen", () => {
    const { pointer, log } = harness({ protocol: "vt200", sgr: true, alternateScreen: true });
    pointer.wheel({ point: { x: 15, y: 25 }, deltaY: -1, deltaMode: 1 });
    expect(log).toEqual(['send "\\u001b[<64;2;2M"']);
  });

  it("sends at most one report per wheel event", () => {
    const { pointer, log } = harness({ protocol: "vt200", sgr: true });
    pointer.wheel({ point: { x: 15, y: 25 }, deltaY: -400, deltaMode: 0 });
    pointer.wheel({ point: { x: 15, y: 25 }, deltaY: 5, deltaMode: 1 });
    expect(log).toEqual(['send "\\u001b[<64;2;2M"', 'send "\\u001b[<65;2;2M"']);
  });

  it("adds up small trackpad deltas instead of reporting each one", () => {
    const { pointer, log } = harness({ protocol: "vt200", sgr: true });
    // 3 px of a 20 px cell, damped to 0.3, crosses one row after 23 events.
    for (let i = 0; i < 22; i++) {
      pointer.wheel({ point: { x: 15, y: 25 }, deltaY: 3, deltaMode: 0 });
    }
    expect(log).toEqual([]);
    pointer.wheel({ point: { x: 15, y: 25 }, deltaY: 3, deltaMode: 0 });
    expect(log).toEqual(['send "\\u001b[<65;2;2M"']);
  });

  it("sends the release of a reported press before typing or a cancel clears it", () => {
    const typed = harness({ protocol: "drag", sgr: true });
    typed.pointer.press({ x: 15, y: 25 });
    typed.log.length = 0;
    typed.pointer.userInput();
    expect(typed.log).toEqual(['send "\\u001b[<0;2;2m"', "clear"]);

    const cancelled = harness({ protocol: "vt200", sgr: true });
    cancelled.pointer.press({ x: 15, y: 25 });
    cancelled.log.length = 0;
    cancelled.pointer.cancel();
    cancelled.pointer.cancel();
    expect(cancelled.log).toEqual(['send "\\u001b[<0;2;2m"']);
  });

  it("stops the edge-scroll timer when disposed", () => {
    const { pointer, cancelled } = harness();
    pointer.press({ x: 15, y: 25 });
    pointer.move({ x: 15, y: 150 });
    const before = cancelled.count;
    pointer.dispose();
    expect(cancelled.count).toBe(before + 1);
  });

  it("drops the selection on user input, as xterm.js does", () => {
    const { pointer, log } = harness();
    pointer.userInput();
    expect(log).toEqual(["clear"]);
  });

  it("ends a drag in progress when input arrives", () => {
    const { pointer, log } = harness();
    pointer.press({ x: 5, y: 5 });
    pointer.move({ x: 60, y: 5 });
    log.length = 0;
    pointer.userInput();
    pointer.move({ x: 90, y: 5 });
    expect(log).toEqual(["clear"]);
  });

  it("leaves the wheel to an open menu or dialog", () => {
    const { pointer, log } = harness({}, true);
    expect(pointer.wheel({ point: { x: 0, y: 0 }, deltaY: -3, deltaMode: 1 })).toBe(false);
    expect(log).toEqual([]);
  });
});
