import { describe, expect, it } from "vitest";
import { encodeTerminalKeyInput } from "@getpaseo/protocol/terminal-key-input";
import { resolveDesktopKeyEvent } from "./terminal-desktop-keys";
import { resolveDesktopTerminalKey, type NativeTerminalKeyEvent } from "./terminal-key-events";

const base = { ctrl: false, shift: false, alt: false, meta: false };
const key = (name: string, mods: Partial<typeof base> = {}): NativeTerminalKeyEvent => ({
  key: name,
  ...base,
  ...mods,
});
const resolve = (event: NativeTerminalKeyEvent, over = {}) =>
  resolveDesktopKeyEvent({
    event,
    isMac: true,
    hasSelection: false,
    enhancedInput: false,
    ...over,
  });

describe("resolveDesktopKeyEvent", () => {
  it("turns the mac editing chords into the shell bytes Electron sends", () => {
    expect(resolve(key("ArrowLeft", { meta: true }))).toEqual({ type: "data", data: "\x01" });
    expect(resolve(key("ArrowRight", { meta: true }))).toEqual({ type: "data", data: "\x05" });
    expect(resolve(key("Backspace", { meta: true }))).toEqual({ type: "data", data: "\x15" });
    expect(resolve(key("ArrowLeft", { alt: true }))).toEqual({ type: "data", data: "\x1bb" });
    expect(resolve(key("ArrowRight", { alt: true }))).toEqual({ type: "data", data: "\x1bf" });
  });

  it("leaves the chords alone off mac", () => {
    expect(resolve(key("ArrowLeft", { alt: true }), { isMac: false })).toEqual({ type: "key" });
  });

  it("sends ESC CR for alt+enter unless the program asked for enhanced keys", () => {
    expect(resolve(key("Enter", { alt: true }))).toEqual({ type: "data", data: "\x1b\r" });
    expect(resolve(key("Enter", { alt: true }), { enhancedInput: true })).toEqual({ type: "key" });
  });

  it("copies on ctrl+c with a selection off mac, and interrupts without one", () => {
    const ctrlC = key("c", { ctrl: true });
    expect(resolve(ctrlC, { isMac: false, hasSelection: true })).toEqual({ type: "copy" });
    expect(resolve(ctrlC, { isMac: false })).toEqual({ type: "key" });
    expect(resolve(ctrlC, { hasSelection: true })).toEqual({ type: "key" });
  });
});

describe("desktop keys through the shared encoder", () => {
  it("encodes shift+enter as the kitty form when enhanced input is on", () => {
    const mode = { kittyKeyboardFlags: 1, win32InputMode: false };
    expect(encodeTerminalKeyInput({ key: "Enter", shift: true }, { inputMode: mode })).toBe(
      "\x1b[13;2u",
    );
    expect(encodeTerminalKeyInput({ key: "Enter", shift: true })).toBe("\r");
  });

  it("keeps modifiers on function and navigation keys", () => {
    expect(encodeTerminalKeyInput({ key: "F5", ctrl: true })).toBe("\x1b[15;5~");
    expect(encodeTerminalKeyInput({ key: "PageUp", shift: true })).toBe("\x1b[5;2~");
    expect(encodeTerminalKeyInput({ key: "Delete", alt: true })).toBe("\x1b[3;3~");
  });

  it("uses application cursor mode for home and end", () => {
    const mode = { kittyKeyboardFlags: 0, win32InputMode: false, applicationCursorKeys: true };
    expect(encodeTerminalKeyInput({ key: "Home" }, { inputMode: mode })).toBe("\x1bOH");
    expect(encodeTerminalKeyInput({ key: "End" }, { inputMode: mode })).toBe("\x1bOF");
    expect(encodeTerminalKeyInput({ key: "End", shift: true }, { inputMode: mode })).toBe(
      "\x1b[1;2F",
    );
    expect(encodeTerminalKeyInput({ key: "Home" })).toBe("\x1b[H");
  });
});

describe("resolveDesktopTerminalKey", () => {
  it("accepts named keys and single characters only", () => {
    expect(resolveDesktopTerminalKey("Enter")).toBe("Enter");
    expect(resolveDesktopTerminalKey("F12")).toBe("F12");
    expect(resolveDesktopTerminalKey("c")).toBe("c");
    expect(resolveDesktopTerminalKey("Nope")).toBeNull();
  });
});
