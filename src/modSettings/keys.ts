/** What the game calls the keys that aren't a letter, a number or F1 to F25. */
const NAMES: Record<string, [name: string, text?: string]> = {
  Space: ["space"],
  Tab: ["tab"],
  Enter: ["enter"],
  Backspace: ["backspace"],
  Insert: ["insert"],
  Delete: ["delete"],
  Home: ["home"],
  End: ["end"],
  PageUp: ["page.up"],
  PageDown: ["page.down"],
  ArrowUp: ["up", "Arrow up"],
  ArrowDown: ["down", "Arrow down"],
  ArrowLeft: ["left", "Arrow left"],
  ArrowRight: ["right", "Arrow right"],
  CapsLock: ["caps.lock"],
  ScrollLock: ["scroll.lock"],
  NumLock: ["num.lock"],
  Pause: ["pause"],
  ShiftLeft: ["left.shift"],
  ShiftRight: ["right.shift"],
  ControlLeft: ["left.control", "Left Ctrl"],
  ControlRight: ["right.control", "Right Ctrl"],
  AltLeft: ["left.alt"],
  AltRight: ["right.alt"],
  Comma: ["comma", ","],
  Period: ["period", "."],
  Slash: ["slash", "/"],
  Semicolon: ["semicolon", ";"],
  Quote: ["apostrophe", "'"],
  BracketLeft: ["left.bracket", "["],
  BracketRight: ["right.bracket", "]"],
  Backslash: ["backslash", "\\"],
  Backquote: ["grave.accent", "`"],
  Minus: ["minus", "-"],
  Equal: ["equal", "="],
  NumpadAdd: ["keypad.add", "Keypad +"],
  NumpadSubtract: ["keypad.subtract", "Keypad -"],
  NumpadMultiply: ["keypad.multiply", "Keypad *"],
  NumpadDivide: ["keypad.divide", "Keypad /"],
  NumpadDecimal: ["keypad.decimal", "Keypad ."],
  NumpadEnter: ["keypad.enter"],
};
const KEYBOARD = "key.keyboard.";

/** What the game calls a key that was pressed. Its place counts, not its letter. */
export function keyOf(code: string) {
  const simple = /^(?:Key([A-Z])|Digit(\d)|(F\d+))$/.exec(code);
  const keypad = /^Numpad(\d)$/.exec(code);
  const name =
    (simple?.[1] ?? simple?.[2] ?? simple?.[3])?.toLowerCase() ??
    (keypad ? `keypad.${keypad[1]}` : NAMES[code]?.[0]);
  return name ? KEYBOARD + name : null;
}

const words = (text: string) => {
  const spaced = text.replaceAll(".", " ");
  return spaced.charAt(0).toUpperCase() + spaced.slice(1);
};
const HELD: Record<string, string> = { CONTROL: "Ctrl + ", SHIFT: "Shift + ", ALT: "Alt + " };

/** A key as the player knows it. */
export function readableKey(key: string) {
  const [plain, held] = key.split(":");
  const name = plain.replace(/^key\.(keyboard\.)?/, "");
  const known = Object.values(NAMES).find(([one]) => one === name);
  return (HELD[held] ?? "") + (known?.[1] ?? words(name));
}
