/** Planning the shortest trip past enough places to get a wanted number of things. */

export interface Stop {
  x: number;
  z: number;
  /** How many of the wanted things are there. */
  count: number;
}

const between = (a: { x: number; z: number }, b: { x: number; z: number }) => Math.hypot(a.x - b.x, a.z - b.z);

export function lengthOf(start: { x: number; z: number }, stops: Stop[]): number {
  return stops.reduce((sum, stop, i) => sum + between(i ? stops[i - 1] : start, stop), 0);
}

const countOf = (stops: Stop[]) => stops.reduce((sum, stop) => sum + stop.count, 0);

/** Where in a route a stop adds the least way. */
function insert(start: { x: number; z: number }, route: Stop[], stop: Stop): Stop[] {
  let best = route.length;
  let least = Infinity;
  for (let i = 0; i <= route.length; i++) {
    const before = i ? route[i - 1] : start;
    const after = route[i];
    const added = between(before, stop) + (after ? between(stop, after) - between(before, after) : 0);
    if (added < least) [best, least] = [i, added];
  }
  return [...route.slice(0, best), stop, ...route.slice(best)];
}

/** Shortens a route by turning stretches of it around, leaving out stops that aren't needed
 * and trading stops for ones that lie better, until none of those helps. */
function improve(start: { x: number; z: number }, route: Stop[], others: Stop[], want: number): Stop[] {
  let best = route;
  let length = lengthOf(start, best);
  const take = (next: Stop[]) => {
    const now = lengthOf(start, next);
    if (now >= length - 0.5) return false;
    [best, length] = [next, now];
    return true;
  };
  for (let better = true, rounds = 0; better && rounds < 60; rounds++) {
    better = false;
    for (let i = 0; i < best.length - 1; i++)
      for (let j = i + 1; j < best.length; j++)
        better = take([...best.slice(0, i), ...best.slice(i, j + 1).reverse(), ...best.slice(j + 1)]) || better;
    for (let i = 0; i < best.length; i++) {
      const rest = best.filter((_, at) => at !== i);
      // Not needed, and the way past it is never shorter than straight on.
      if (countOf(rest) >= want) {
        [best, length, better] = [rest, lengthOf(start, rest), true];
        continue;
      }
      // Moved elsewhere, or traded.
      better = take(insert(start, rest, best[i])) || better;
      for (const other of others) {
        if (best.includes(other) || countOf(rest) + other.count < want) continue;
        better = take(insert(start, rest, other)) || better;
      }
    }
  }
  return best;
}

/**
 * The stops of a short trip from `start` that passes at least `want` things, in order. All of
 * them if there aren't enough. Not sure to be the very shortest, which would take too long.
 */
export function planRoute(start: { x: number; z: number }, places: Stop[], want: number): Stop[] {
  const useful = places.filter((p) => p.count > 0);
  const nearest = [...useful].sort((a, b) => between(start, a) - between(start, b));
  let best: Stop[] = [];
  let most = 0;
  let least = Infinity;
  // A few different first stops, as the closest one is not always the best way in.
  for (const first of nearest.slice(0, 6)) {
    const route = [first];
    const left = new Set(useful);
    left.delete(first);
    while (countOf(route) < want && left.size) {
      const last = route[route.length - 1];
      let next: Stop | undefined;
      let score = Infinity;
      for (const place of left) {
        const cost = between(last, place) / place.count;
        if (cost < score) [next, score] = [place, cost];
      }
      route.push(next!);
      left.delete(next!);
    }
    const done = improve(start, route, useful, Math.min(want, countOf(route)));
    const got = Math.min(want, countOf(done));
    const length = lengthOf(start, done);
    if (got > most || (got === most && length < least)) [best, most, least] = [done, got, length];
  }
  return best;
}
