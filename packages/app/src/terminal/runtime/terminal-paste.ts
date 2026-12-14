export interface TerminalPasteInput {
  text: string;
  bracketedPaste: boolean;
}

export interface TerminalClipboardReader {
  readText: () => Promise<string>;
}

export interface TerminalPaster {
  paste: (text: string) => void;
}

export interface PasteTerminalClipboardInput {
  clipboard: TerminalClipboardReader;
  terminal: TerminalPaster;
}

const BRACKETED_PASTE_START = "\x1b[200~";
const BRACKETED_PASTE_END = "\x1b[201~";

export function encodeTerminalPaste(input: TerminalPasteInput): string {
  if (!input.bracketedPaste) {
    return input.text;
  }

  const payload = input.text.replaceAll(BRACKETED_PASTE_END, "[201~");
  return `${BRACKETED_PASTE_START}${payload}${BRACKETED_PASTE_END}`;
}

/** Pastes clipboard text. Returns whether there was text to paste. */
export async function pasteTerminalClipboard(input: PasteTerminalClipboardInput): Promise<boolean> {
  const text = await input.clipboard.readText();
  if (text.length === 0) {
    return false;
  }

  input.terminal.paste(text);
  return true;
}

/** xterm.js turns every line break of a paste into CR, bracketed or not. */
export function normalizePasteLineBreaks(text: string): string {
  return text.replace(/\r?\n/g, "\r");
}
