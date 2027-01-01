import type { ServerStatus } from "./api";

const amount = new Intl.NumberFormat("en");

/** Such as "Pim, TrainTom and 3 more". Empty if the server doesn't say. */
export function whoIsOn({ names, players }: ServerStatus) {
  const shown = names.slice(0, 5);
  const more = Math.max(players ?? 0, names.length) - shown.length;
  if (!shown.length) return "";
  if (more > 0) return `${shown.join(", ")} and ${amount.format(more)} more`;
  return shown.length === 1 ? shown[0] : `${shown.slice(0, -1).join(", ")} and ${shown.at(-1)}`;
}
