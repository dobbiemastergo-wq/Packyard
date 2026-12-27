// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, test } from "vitest";
import { plainly, Problem } from "./ui";

const error = "Couldn't reach the server.\n\nDetails: error sending request: dns error";

test("shows the technical part of an error only when asked", async () => {
  const box = document.createElement("div");
  const root = createRoot(box);
  await act(async () => root.render(<Problem text={error} />));
  expect(box.textContent).toBe("Couldn't reach the server. Details");
  await act(async () => box.querySelector("button")!.click());
  expect(box.textContent).toContain("dns error");
  await act(async () => root.render(<Problem text="The pack is gone" />));
  expect(box.innerHTML).toBe("The pack is gone");
  expect(plainly(error)).toBe("Couldn't reach the server.");
});
