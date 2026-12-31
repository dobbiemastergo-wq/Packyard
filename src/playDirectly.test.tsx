// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import type { Pack, Played } from "./api";
import { PlayButton } from "./PlayButton";
import { ServerRow } from "./servers/Servers";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke, Channel: class {} }));

const pack: Pack = {
  id: "p",
  name: "Mine",
  version: "1",
  minecraft: "1.21.1",
  loader: "fabric",
  loader_version: "0.16.14",
  files: [],
};
const server = { name: "Friends", address: "a.example", icon: null, last_played: null };

it("says what happens after Play, and shows the game right away", async () => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true });
  let played: Played = "launcher";
  let pick: string | null = "Mine: Friends";
  let games: string[] = [];
  invoke.mockImplementation(async (command: string) => {
    if (command === "playing") return games;
    if (command === "can_close_launcher") return false;
    if (command === "check_memory") return { needs: 4, free: 9e9, enough: true };
    if (command === "join_server") return pick;
    if (command === "play") {
      if (played.startsWith("started")) games = ["p"];
      return played;
    }
    return null;
  });
  const box = document.createElement("div");
  document.body.append(box);
  const root = createRoot(box);
  const onNotice = vi.fn();
  const onError = vi.fn();
  await act(async () =>
    root.render(
      <>
        <PlayButton {...{ pack, onNotice, onError }} />
        <ServerRow {...{ pack, server, onNotice, onError }} about="" />
      </>,
    ),
  );
  const press = (which: string) =>
    act(async () => {
      box.querySelector<HTMLButtonElement>(which)!.click();
      await new Promise((done) => setTimeout(done, 20));
    });
  const said = () => onNotice.mock.lastCall![0];

  await press("button.big");
  expect(said()).toMatchObject({ stay: true, text: expect.stringContaining("press Play there") });
  await press('[aria-label="Play on Friends"]');
  expect(said().text).toContain("Pick “Mine: Friends”");

  pick = null;
  await press('[aria-label="Play on Friends"]');
  expect(said().text).toContain("Minecraft is starting");
  expect(said().stay).toBeUndefined();
  expect(box.textContent).not.toContain("Playing");
  played = "started";
  await press("button.big");
  expect(said().text).toContain("Minecraft is starting");
  expect(box.textContent).toContain("Playing");
  expect(onError).not.toHaveBeenCalled();
  act(() => root.unmount());
});
