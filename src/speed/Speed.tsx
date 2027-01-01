import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import type { Pack } from "../api";
import { Glyph } from "../icons";
import { usePlaying } from "../playing";
import { Dialog, Problem } from "../ui";
import { measureSpeed, type SpeedRun, speedRuns, stopMeasuring } from "./api";
import { changes, difference } from "./words";
import "./speed.css";

const SECONDS = 60;

/** How fast the game runs, which mods take the time, and whether that got better. */
export function Speed(props: {
  pack: Pack;
  /** The menu that has the button, to close it. */
  menu?: string;
}) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button popoverTarget={props.menu} popoverTargetAction="hide" onClick={() => setOpen(true)}>
        <Glyph name="clock" />
        Measure speed
      </button>
      {/* Not inside the menu, which hides what is in it when it closes. */}
      {open &&
        createPortal(<SpeedDialog pack={props.pack} onClose={() => setOpen(false)} />, document.body)}
    </>
  );
}

function SpeedDialog({ pack, onClose }: { pack: Pack; onClose: () => void }) {
  const playing = usePlaying(pack.id);
  const [runs, setRuns] = useState<SpeedRun[]>([]);
  /** Seconds still to go. */
  const [left, setLeft] = useState<number>();
  const [error, setError] = useState<string>();
  const measuring = left !== undefined;

  useEffect(() => {
    speedRuns(pack.id).then(setRuns, (e) => setError(String(e)));
  }, [pack.id]);

  useEffect(() => {
    if (!measuring) return;
    const timer = setInterval(() => setLeft((s) => s && Math.max(s - 1, 1)), 1000);
    return () => clearInterval(timer);
  }, [measuring]);

  async function measure() {
    setError(undefined);
    setLeft(SECONDS);
    try {
      const run = await measureSpeed(pack.id);
      setRuns((before) => [run, ...before]);
    } catch (e) {
      setError(String(e));
    }
    setLeft(undefined);
  }

  function close() {
    if (measuring) void stopMeasuring(pack.id).catch(() => {});
    onClose();
  }

  const [now, before] = runs;
  return (
    <Dialog title="Speed" onClose={close}>
      <div className="speed">
        <p>
          {measuring
            ? "Keep playing as you normally would."
            : playing
              ? "Stand somewhere in your world, then measure. It takes a minute."
              : "Start the game and open a world first."}
        </p>
        {error && (
          <p role="alert">
            <Problem text={error} />
          </p>
        )}
        {now && (
          <>
            <p className="numbers" role="status">
              <strong>{now.fps} FPS</strong>
              <span>{now.low} in the slowest moments</span>
            </p>
            {before && (
              <p>
                {difference(now, before)} ({before.fps} FPS).
                <br />
                <small>{changes(now)}</small>
              </p>
            )}
            {now.mods.length > 0 ? (
              <div className="scroll">
                <table>
                  <thead>
                    <tr>
                      <th>Mods that take the most time</th>
                      <th>Picture</th>
                      <th>World</th>
                    </tr>
                  </thead>
                  <tbody>
                    {now.mods.map((m) => (
                      <tr key={m.path}>
                        <td>{m.title}</td>
                        <td>{m.draws}%</td>
                        <td>{m.world}%</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ) : (
              <p>No mod took much time.</p>
            )}
            <p>
              <small>
                Work a mod gives your graphics card isn't counted. To compare, stand in the same
                place, with VSync and the frame limit off.
              </small>
            </p>
          </>
        )}
        <div className="buttons" data-keep={measuring || undefined}>
          <button onClick={close}>{measuring ? "Stop" : "Close"}</button>
          <button className="primary" disabled={!playing || measuring} onClick={() => void measure()}>
            <Glyph name="play" />
            {measuring ? `${left} seconds left` : now ? "Measure again" : "Measure"}
          </button>
        </div>
      </div>
    </Dialog>
  );
}
