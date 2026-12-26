/**
 * Keyboard event -> Tauri global-shortcut accelerator normalization.
 * Supports Stream Deck / external macro pad bindings (modifiers + key or F-keys).
 */

export interface KeyCaptureEventLike {
  key: string;
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

const MODIFIER_ONLY_KEYS = new Set([
  "Control",
  "Alt",
  "Shift",
  "Meta",
  "OS",
  "AltGraph",
]);

/**
 * Converts a browser `KeyboardEvent` into a Tauri-compatible global shortcut string
 * (e.g. `"Ctrl+Alt+F9"`, `"Alt+Shift+P"`, `"F13"`).
 * Returns `null` if only modifier keys were pressed or the key is unsupported.
 */
export function formatCapturedHotkey(ev: KeyCaptureEventLike): string | null {
  if (MODIFIER_ONLY_KEYS.has(ev.key)) {
    return null;
  }

  const mainKey = normalizeMainKey(ev.code, ev.key);
  if (!mainKey) {
    return null;
  }

  const parts: string[] = [];
  if (ev.ctrlKey) parts.push("Ctrl");
  if (ev.altKey) parts.push("Alt");
  if (ev.shiftKey) parts.push("Shift");
  if (ev.metaKey) parts.push("Super");

  // Single F13-F24 keys are popular for Stream Deck without modifiers;
  // regular alphanumeric keys require at least one modifier to avoid breaking typing.
  const isExtendedFunctionKey = /^F(1[3-9]|2[0-4])$/.test(mainKey);
  if (parts.length === 0 && !isExtendedFunctionKey && !/^F([1-9]|1[0-2])$/.test(mainKey)) {
    return null;
  }

  parts.push(mainKey);
  return parts.join("+");
}

function normalizeMainKey(code: string, key: string): string | null {
  if (/^Key([A-Z])$/.test(code)) {
    return code.slice(3);
  }
  if (/^Digit([0-9])$/.test(code)) {
    return code.slice(5);
  }
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) {
    return code;
  }
  if (/^Numpad([0-9])$/.test(code)) {
    return `Num${code.slice(6)}`;
  }

  const specialMap: Record<string, string> = {
    Space: "Space",
    Tab: "Tab",
    Enter: "Enter",
    Backspace: "Backspace",
    Delete: "Delete",
    Insert: "Insert",
    Home: "Home",
    End: "End",
    PageUp: "PageUp",
    PageDown: "PageDown",
    ArrowUp: "Up",
    ArrowDown: "Down",
    ArrowLeft: "Left",
    ArrowRight: "Right",
    Minus: "-",
    Equal: "=",
    BracketLeft: "[",
    BracketRight: "]",
    Backslash: "\\",
    Semicolon: ";",
    Quote: "'",
    Comma: ",",
    Period: ".",
    Slash: "/",
    Backquote: "`",
    Pause: "Pause",
    ScrollLock: "ScrollLock",
  };
  if (code in specialMap) {
    return specialMap[code];
  }
  if (/^F([1-9]|1[0-9]|2[0-4])$/i.test(key)) {
    return key.toUpperCase();
  }
  return null;
}

export function formatHotkeyDisplay(shortcut: string, emptyLabel = "Not set"): string {
  const trimmed = shortcut.trim();
  return trimmed.length > 0 ? trimmed : emptyLabel;
}
