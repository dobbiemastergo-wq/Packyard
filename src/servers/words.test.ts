import { expect, test } from "vitest";
import type { ServerStatus } from "./api";
import { whoIsOn } from "./words";

const status = (more: Partial<ServerStatus>): ServerStatus => ({
  players: null,
  max_players: null,
  names: [],
  version: null,
  ping: 34,
  icon: null,
  ...more,
});

test("says who is on a server", () => {
  expect(whoIsOn(status({ players: 4 }))).toBe("");
  expect(whoIsOn(status({ players: 1, names: ["Pim"] }))).toBe("Pim");
  expect(whoIsOn(status({ players: 2, names: ["Pim", "Amy"] }))).toBe("Pim and Amy");
  expect(whoIsOn(status({ players: 9, names: ["Pim", "Amy"] }))).toBe("Pim, Amy and 7 more");
  const many = ["a1", "b1", "c1", "d1", "e1", "f1"];
  expect(whoIsOn(status({ names: many }))).toBe("a1, b1, c1, d1, e1 and 1 more");
});
