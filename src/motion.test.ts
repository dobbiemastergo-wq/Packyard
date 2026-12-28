// @vitest-environment jsdom
import { expect, test } from "vitest";
import { still, wayOf } from "./motion";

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
