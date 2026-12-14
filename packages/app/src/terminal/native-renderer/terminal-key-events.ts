export type NativeTerminalKey = "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight";

export interface NativeTerminalKeyEvent {
  /** Arrows on iOS and Android; the GPUI desktop input sends every key it does not leave to the IME. */
  key: string;
  ctrl: boolean;
  shift: boolean;
  alt: boolean;
  meta: boolean;
}

export type NativeTerminalKeyHandler = (event: NativeTerminalKeyEvent) => Promise<void> | void;

export function resolveNativeTerminalKey(key: string): NativeTerminalKey | null {
  switch (key) {
    case "ArrowUp":
    case "ArrowDown":
    case "ArrowLeft":
    case "ArrowRight":
      return key;
    default:
      return null;
  }
}

/**
 * Physical keyboards report the DOM `code`. UIKit leaves `key` as a sentinel
 * for Left/Right, so the code is the only reliable identifier there.
 */
export function resolveHardwareTerminalKey(input: {
  key?: string;
  code?: string;
}): NativeTerminalKey | null {
  return resolveNativeTerminalKey(input.code ?? "") ?? resolveNativeTerminalKey(input.key ?? "");
}

export function createNativeTerminalKeyEvent(
  key: NativeTerminalKey,
  modifiers: { ctrl?: boolean; shift?: boolean; alt?: boolean; meta?: boolean } = {},
): NativeTerminalKeyEvent {
  return {
    key,
    ctrl: modifiers.ctrl ?? false,
    shift: modifiers.shift ?? false,
    alt: modifiers.alt ?? false,
    meta: modifiers.meta ?? false,
  };
}

const DESKTOP_NAMED_KEYS = new Set([
  "Enter",
  "Tab",
  "Backspace",
  "Escape",
  "Home",
  "End",
  "Insert",
  "Delete",
  "PageUp",
  "PageDown",
  ...Array.from({ length: 12 }, (_, index) => `F${index + 1}`),
]);

/** GPUI desktop: a DOM-style key name or one character (the encoder applies ctrl and alt to it). */
export function resolveDesktopTerminalKey(key: string): string | null {
  const arrow = resolveNativeTerminalKey(key);
  if (arrow) return arrow;
  if (DESKTOP_NAMED_KEYS.has(key)) return key;
  return key.length > 0 && [...key].length === 1 ? key : null;
}
