export type Dimension = "overworld" | "nether";
export type Spot = { x: number; y: number; z: number };

export const other = (from: Dimension): Dimension => (from === "overworld" ? "nether" : "overworld");

/** Where the game starts looking for the other portal. */
export function across(from: Dimension, spot: Spot): Spot {
  const scale = (value: number) => Math.floor(from === "overworld" ? value / 8 : value * 8);
  return { x: scale(spot.x), y: spot.y, z: scale(spot.z) };
}

/** How far to each side the game looks, in blocks of the dimension you arrive in. */
export const reach = (to: Dimension) => (to === "nether" ? 16 : 128);

/** Whether going through the portal at `from` finds the one at `to`. */
export function finds(dimension: Dimension, from: Spot, to: Spot): boolean {
  const aim = across(dimension, from);
  const range = reach(other(dimension));
  return Math.abs(aim.x - to.x) <= range && Math.abs(aim.z - to.z) <= range;
}
