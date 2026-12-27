/** Planning the shortest trip past enough places to get a wanted number of things. */

export interface Stop {
  x: number;
  z: number;
  /** How many of the wanted things are there. */
  count: number;
}

const between = (a: { x: number; z: number }, b: { x: number; z: number }) => Math.hypot(a.x - b.x, a.z - b.z);

/** The way along a route, and home again if `back`. */
export function lengthOf(start: { x: number; z: number }, stops: Stop[], back = false): number {
  const way = stops.reduce((sum, stop, i) => sum + between(i ? stops[i - 1] : start, stop), 0);
  return back && stops.length ? way + between(stops[stops.length - 1], start) : way;
}

const countOf = (stops: Stop[]) => stops.reduce((sum, stop) => sum + stop.count, 0);

type Point = { x: number; z: number };

/** How much longer a route gets with a stop put at `i`. */
function added(start: Point, route: Stop[], stop: Stop, i: number, back: boolean): number {
  const before = i ? route[i - 1] : start;
  const after = route[i] ?? (back ? start : undefined);
  return between(before, stop) + (after ? between(stop, after) - between(before, after) : 0);
}

/** Where in a route a stop adds the least way, and how much that is. */
function cheapest(start: Point, route: Stop[], stop: Stop, back: boolean): [number, number] {
  let best = route.length;
  let least = added(start, route, stop, best, back);
  for (let i = 0; i < route.length; i++) {
    const way = added(start, route, stop, i, back);
    if (way < least) [best, least] = [i, way];
  }
  return [best, least];
}

/** Adds stops where they cost the least way for what they hold, until there is enough.
 * `doubt` makes it pass over good ones now and then, to find other routes. */
function fill(start: Point, route: Stop[], others: Stop[], want: number, back: boolean, doubt: () => number): void {
  const used = new Set(route);
  for (let got = countOf(route); got < want; ) {
    let next: Stop | undefined;
    let where = 0;
    let score = Infinity;
    for (const place of others) {
      if (used.has(place)) continue;
      const [i, way] = cheapest(start, route, place, back);
      const cost = (way / Math.min(place.count, want - got)) * doubt();
      if (cost < score) [next, where, score] = [place, i, cost];
    }
    if (!next) return;
    route.splice(where, 0, next);
    used.add(next);
    got += next.count;
  }
}

/** Shortens a route by turning stretches of it around, moving stops and leaving out those
 * that aren't needed, until none of that helps. */
function tidy(start: Point, route: Stop[], want: number, back: boolean): void {
  const at = (i: number) => (i < 0 ? start : route[i]);
  let spare = countOf(route) - want;
  for (let better = true, rounds = 0; better && rounds < 30; rounds++) {
    better = false;
    for (let i = 0; i < route.length - 1; i++)
      for (let j = i + 1; j < route.length; j++) {
        const end = route[j + 1] ?? (back ? start : undefined);
        const now = between(at(i - 1), route[i]) + (end ? between(route[j], end) : 0);
        const turned = between(at(i - 1), route[j]) + (end ? between(route[i], end) : 0);
        if (turned > now - 0.5) continue;
        for (let a = i, b = j; a < b; a++, b--) [route[a], route[b]] = [route[b], route[a]];
        better = true;
      }
    for (let i = 0; i < route.length; i++) {
      const [stop] = route.splice(i, 1);
      // Not needed, and the way past it is never shorter than straight on.
      if (stop.count <= spare) {
        spare -= stop.count;
        better = true;
        i--;
        continue;
      }
      const [where, way] = cheapest(start, route, stop, back);
      const moved = way < added(start, route, stop, i, back) - 0.5;
      route.splice(moved ? where : i, 0, stop);
      better ||= moved;
    }
  }
}

/** A few of the stops taken out: ones close together, a stretch, or the whole end. */
function ruin(route: Stop[], random: () => number): Stop[] {
  const some = 1 + Math.floor(random() * Math.min(8, route.length));
  const from = Math.floor(random() * route.length);
  const how = random();
  if (how < 0.4) {
    const near = [...route].sort((a, b) => between(route[from], a) - between(route[from], b));
    const gone = new Set(near.slice(0, some));
    return route.filter((s) => !gone.has(s));
  }
  if (how < 0.75) return [...route.slice(0, from), ...route.slice(from + some)];
  return route.slice(0, from);
}

/**
 * The stops of a short trip from `start` that passes at least `want` things, in order. All of
 * them if there aren't enough. With `back`, the way home counts too. Not sure to be the very shortest, which would take too long:
 * it keeps taking a route apart and putting it together again, and keeps what got shorter.
 */
export function planRoute(start: Point, places: Stop[], want: number, back = false): Stop[] {
  const useful = places.filter((p) => p.count > 0);
  const goal = Math.min(want, countOf(useful));
  if (goal <= 0) return [];
  // The same question gets the same route.
  let seed = 1;
  const random = () => (seed = (seed * 48271) % 2147483647) / 2147483647;
  let now: Stop[] = [];
  fill(start, now, useful, goal, back, () => 1);
  tidy(start, now, goal, back);
  let length = lengthOf(start, now, back);
  let best = now;
  let least = length;
  // Less often for long routes through many places, as each try costs more.
  const tries = Math.round(Math.min(3000, Math.max(150, 6e6 / (useful.length * now.length))));
  for (let i = 0; i < tries; i++) {
    // Now and then from a first stop anywhere, to try another part of the world.
    const next = random() < 0.05 ? [useful[Math.floor(random() * useful.length)]] : ruin(now, random);
    fill(start, next, useful, goal, back, () => 0.7 + 0.6 * random());
    tidy(start, next, goal, back);
    const way = lengthOf(start, next, back);
    if (way < least) [best, least] = [next, way];
    // A slightly longer one is carried on with too, so as not to get stuck.
    if (way < length || way < least * (1 + 0.05 * (1 - i / tries))) [now, length] = [next, way];
  }
  return best;
}
