// @vitest-environment jsdom
import { expect, test } from "vitest";
import { inPane, paneFor, still, wayInList, wayOf } from "./motion";

test("goes the way of the tab or the back button", () => {
  document.body.innerHTML = `
    <nav class="tabs"><button>Packs</button><button aria-pressed="true">News</button><button><span>Tools</span></button></nav>
    <button class="quiet back">Back</button><button class="other">Play</button>`;
  const [packs, news] = document.querySelectorAll(".tabs button");
  expect(wayOf(packs!)).toBe("left");
  expect(wayOf(news!)).toBe("");
  expect(wayOf(document.querySelector(".tabs span"))).toBe("right");
  expect(wayOf(document.querySelector(".back"))).toBe("left");
  expect(wayOf(document.querySelector(".other"))).toBe("");
});

test("what leaves keeps its choices and can't be found", () => {
  document.body.innerHTML = `<div><select aria-label="Difficulty"><option>Peaceful</option><option>Hard</option></select></div>`;
  document.querySelector("select")!.value = "Hard";
  const copy = still(document.querySelector("div")!);
  expect(copy.querySelector("select")!.value).toBe("Hard");
  expect(copy.querySelector("[aria-label]")).toBeNull();
});

test("goes up or down in a list that goes down", () => {
  document.body.innerHTML = `<nav class="tabs"><button aria-pressed="true">Minecraft</button><button>Look</button></nav>`;
  const [minecraft, look] = document.querySelectorAll("button");
  const at = (top: number) => () => ({ top, height: 30 }) as DOMRect;
  minecraft!.getBoundingClientRect = at(0);
  look!.getBoundingClientRect = at(32);
  expect(wayOf(look!)).toBe("down");
  minecraft!.removeAttribute("aria-pressed");
  look!.setAttribute("aria-pressed", "true");
  expect(wayOf(minecraft!)).toBe("up");
});

test("goes by the order of a list that drops down", () => {
  expect(wayInList(0, 2)).toBe("down");
  expect(wayInList(2, 1)).toBe("up");
  expect(wayInList(1, 1)).toBe("");
});

test("what swaps in a pane stays behind one another, inside it", () => {
  const rect = (top: number, height: number) =>
    ({ left: 0, right: 100, width: 100, top, height, bottom: top + height }) as DOMRect;
  const pane = paneFor([rect(50, 300)], [rect(50, 100)])!;
  expect(pane).toEqual({ left: 0, top: 50, width: 100, height: 300 });
  // The new one starts one length further down, out of sight, as the old one ends up above.
  expect(inPane(pane, rect(50, 100), "down", 1)).toEqual({ translate: "0px 316px", clipPath: "inset(-316px -40px 116px -40px round 16px)" });
  expect(inPane(pane, rect(50, 300), "up", 1)).toEqual({ translate: "0px -316px", clipPath: "inset(316px -40px -316px -40px round 16px)" });
});
