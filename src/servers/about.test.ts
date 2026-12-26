import { expect, test } from "vitest";
import { about } from "./PublicServers";

const server = {
  project_id: "a",
  name: "A",
  summary: "",
  icon_url: null,
  address: "play.example.net",
};

test("says who is on a server and what it is played with", () => {
  const modpack = { kind: "modpack", project: "p", version: "v", name: "Pack" } as const;
  expect(about({ ...server, players: 1351, content: modpack })).toBe(
    "1,351 playing · Modpack: Pack",
  );
  const vanilla = { kind: "vanilla", minecraft: "1.21.11" } as const;
  expect(about({ ...server, players: null, content: vanilla })).toBe("Minecraft 1.21.11");
});
