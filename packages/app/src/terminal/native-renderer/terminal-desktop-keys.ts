import { resolveMacTerminalEditingShortcut } from "@/utils/terminal-keys";
import type { NativeTerminalKeyEvent } from "./terminal-key-events";

export type DesktopKeyResolution =
  | { type: "data"; data: string }
  | { type: "copy" }
  | { type: "key" };

// The GPUI desktop input sends raw keys; this applies the same shortcuts the Electron client
// does before the shared key encoder runs.
export function resolveDesktopKeyEvent(input: {
  event: NativeTerminalKeyEvent;
  isMac: boolean;
  hasSelection: boolean;
  enhancedInput: boolean;
}): DesktopKeyResolution {
  const { event } = input;
  if (input.isMac) {
    const data = resolveMacTerminalEditingShortcut({
      key: event.key,
      ctrlKey: event.ctrl,
      shiftKey: event.shift,
      altKey: event.alt,
      metaKey: event.meta,
    });
    if (data !== null) return { type: "data", data };
  } else if (
    event.ctrl &&
    !event.shift &&
    !event.alt &&
    !event.meta &&
    event.key.toLowerCase() === "c" &&
    input.hasSelection
  ) {
    return { type: "copy" };
  }
  // xterm.js sends ESC CR for alt+enter; the encoder only knows the enhanced forms.
  if (
    event.key === "Enter" &&
    event.alt &&
    !event.ctrl &&
    !event.shift &&
    !event.meta &&
    !input.enhancedInput
  ) {
    return { type: "data", data: "\x1b\r" };
  }
  return { type: "key" };
}
