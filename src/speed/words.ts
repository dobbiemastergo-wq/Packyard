import type { SpeedRun } from "./api";

/** What was done to the mods between two measurements. */
export function changes(run: SpeedRun): string {
  const parts = (
    [
      ["Added", run.added],
      ["Removed", run.removed],
      ["Updated", run.updated],
    ] as const
  ).filter(([, titles]) => titles.length > 0);
  if (!parts.length) return "Same mods";
  return parts
    .map(([done, titles]) => `${done} ${titles.length > 3 ? `${titles.length} mods` : titles.join(", ")}`)
    .join(" · ");
}

/** How much faster or slower, such as "12 FPS faster". */
export function difference(now: SpeedRun, before: SpeedRun): string {
  const more = now.fps - before.fps;
  // Two measurements of the same game are never exactly alike.
  if (Math.abs(more) <= before.fps * 0.05) return "About as fast as before";
  return `${Math.abs(more)} FPS ${more > 0 ? "faster" : "slower"} than before`;
}
