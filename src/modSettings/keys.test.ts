import { expect, test } from "vitest";
import { keyOf, readableKey } from "./keys";

test("knows what the game calls a key", () => {
  const codes = ["KeyR", "Digit4", "F12", "Numpad7", "NumpadAdd", "PageUp", "Quote"];
  expect(codes.map(keyOf)).toEqual(
    ["r", "4", "f12", "keypad.7", "keypad.add", "page.up", "apostrophe"].map(
      (name) => `key.keyboard.${name}`,
    ),
  );
  expect(keyOf("MediaPlayPause")).toBeNull();
});

test("shows keys as the player knows them", () => {
  const keys = ["key.keyboard.r:CONTROL", "key.keyboard.page.up", "key.keyboard.slash", "key.mouse.4"];
  expect(keys.map(readableKey)).toEqual(["Ctrl + R", "Page up", "/", "Mouse 4"]);
});
