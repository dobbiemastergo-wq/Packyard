// @vitest-environment jsdom
import { afterEach, expect, it } from "vitest";
import { startMouseBack } from "./mouseBack";

let end: () => void;
afterEach(() => end());

const press = (button: number) =>
  window.dispatchEvent(new MouseEvent("mouseup", { button, cancelable: true }));

it("clicks the way back that shows, and nothing while a dialog asks", () => {
  document.body.innerHTML = `<main>
    <div hidden><button class="back" id="away">Away</button></div>
    <button class="back" id="near">Mod list</button>
    <button class="back" id="far">Your packs</button>
  </main>`;
  const clicked: string[] = [];
  for (const button of document.querySelectorAll("button")) {
    button.onclick = () => clicked.push(button.id);
  }
  end = startMouseBack();
  press(0);
  press(3);
  expect(clicked).toEqual(["near"]);
  document.body.append(Object.assign(document.createElement("dialog"), { open: true }));
  press(3);
  expect(clicked).toEqual(["near"]);
});
