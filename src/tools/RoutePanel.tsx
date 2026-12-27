import { useState } from "react";
import { type Place, type Point, routePlaces, type View } from "./api";
import { lengthOf, planRoute, type Stop } from "./route";
import { Art } from "./Picture";
import { prizes, wayTo } from "./words";

/** The most that one route may be asked to get. */
const MOST = 50;

export interface RouteStop extends Stop {
  kind: string;
}

export interface Route {
  start: Point;
  stops: RouteStop[];
  /** What was counted, in words. */
  what: string;
  want: number;
  /** Whether it ends where it started. */
  back: boolean;
}

export interface Choice {
  name: string;
  kind: string;
  prize: boolean;
}

/** Asks what to collect and how much, and lists the stops of the way there. */
export function RoutePanel(props: {
  view: View;
  choices: Choice[];
  icons: Record<string, string>;
  from: Point;
  fromWhat: string;
  /** Whether a place was marked as visited, so that the route passes it by. */
  visited: (place: Place) => boolean;
  route: Route | undefined;
  onRoute: (route: Route | undefined) => void;
  onStop: (stop: RouteStop) => void;
  onError: (error: unknown) => void;
}) {
  const [chosen, setChosen] = useState("");
  const [amount, setAmount] = useState("3");
  const [busy, setBusy] = useState(false);
  const [back, setBack] = useState(false);
  const choice = props.choices.find((c) => c.name === chosen) ?? props.choices[0];
  const want = Math.min(Math.max(Math.floor(Number(amount)) || 0, 0), MOST);

  async function make(back: boolean) {
    setBusy(true);
    try {
      const found = await routePlaces(props.view, choice.kind, props.from, want, choice.prize);
      const places = found
        .filter((p) => !props.visited(p))
        .map((p) => ({ kind: p.kind, x: p.x, z: p.z, count: choice.prize ? (p.prize ?? 0) : 1 }));
      const stops = planRoute({ x: props.from[0], z: props.from[1] }, places, want, back) as RouteStop[];
      if (!stops.length) props.onError("Nothing like that was found within reach.");
      props.onRoute(stops.length ? { start: props.from, stops, what: choice.name, want, back } : undefined);
    } catch (error) {
      props.onError(error);
    } finally {
      setBusy(false);
    }
  }

  const route = props.route;
  const got = route?.stops.reduce((sum, stop) => sum + stop.count, 0) ?? 0;
  const at = (i: number): Point => (i < 0 ? route!.start : [route!.stops[i].x, route!.stops[i].z]);
  return (
    <div className="route">
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void make(back);
        }}
      >
        <input aria-label="How many" type="number" min={1} max={MOST} value={amount} onChange={(e) => setAmount(e.target.value)} />
        <select aria-label="What to collect" value={choice?.name} onChange={(e) => setChosen(e.target.value)}>
          {props.choices.map((c) => (
            <option key={c.name}>{c.name}</option>
          ))}
        </select>
        <label className="check">
          <input
            type="checkbox"
            checked={back}
            disabled={busy}
            onChange={(e) => {
              setBack(e.target.checked);
              // A route that is shown is planned again, as other stops may now be better.
              if (props.route) void make(e.target.checked);
            }}
          />
          Come back to the start
        </label>
        <button className="primary" disabled={busy || !want || !choice}>
          {busy ? "Working it out…" : "Make route"}
        </button>
      </form>
      <p className="seed-hint">Starts at {props.fromWhat}. Right-click the map first to start somewhere else.</p>
      {route && (
        <>
          <div className="all-none">
            <span>
              {got < route.want ? `Only ${got} found. ` : ""}
              {route.stops.length} stop{route.stops.length === 1 ? "" : "s"},{" "}
              {Math.round(lengthOf({ x: route.start[0], z: route.start[1] }, route.stops, route.back)).toLocaleString("en")} blocks
              {route.back ? " there and back" : ""}
            </span>
            <button className="quiet" onClick={() => props.onRoute(undefined)}>
              Clear
            </button>
          </div>
          <ol>
            {route.stops.map((stop, i) => (
              <li key={`${stop.x} ${stop.z}`}>
                <button className={props.visited(stop) ? "visited" : ""} onClick={() => props.onStop(stop)}>
                  <b>{i + 1}</b>
                  <Art name={prizes[stop.kind]?.name === route.what ? prizes[stop.kind].icon : stop.kind} icons={props.icons} />
                  <span>
                    X {stop.x}, Z {stop.z}
                    <small>
                      {wayTo(at(i), at(i - 1))}
                      {prizes[stop.kind]?.name === route.what && stop.count > 1 ? `, ${stop.count} of them` : ""}
                    </small>
                  </span>
                </button>
              </li>
            ))}
          </ol>
          {route.back && <p className="seed-hint">Then back to the start: {wayTo(route.start, at(route.stops.length - 1))}.</p>}
        </>
      )}
    </div>
  );
}
