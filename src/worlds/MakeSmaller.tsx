import { useEffect, useState } from "react";
import type { Notice } from "../App";
import type { Pack } from "../api";
import { downloads, useJobs } from "../downloads/downloads";
import type { World } from "../history/api";
import { size } from "../history/words";
import { Dialog, Problem, Progress } from "../ui";
import { type Land, makeWorldSmaller, worldLand } from "./api";

const visit = (seconds: number) =>
  seconds < 60 ? `${seconds} seconds` : seconds === 60 ? "1 minute" : `${seconds / 60} minutes`;

/** Takes land out of a world where nobody really was. */
export function MakeSmaller(props: {
  pack: Pack;
  world: World;
  onSmaller: () => void;
  onNotice: (notice: Notice) => void;
  onBack: () => void;
  onClose: () => void;
}) {
  const { pack, world } = props;
  const [land, setLand] = useState<Land | null>(null);
  const [seconds, setSeconds] = useState(60);
  const [error, setError] = useState("");
  const [looking, setLooking] = useState(0);
  const step = useJobs().find((job) => job.id === looking)?.step ?? null;

  useEffect(() => {
    let current = true;
    const id = downloads.run({
      label: `Looking for empty land in ${world.name}`,
      pack,
      hide: "after",
      work: (onStep) => worldLand(pack.id, world.folder, onStep),
      done: (found) => current && setLand(found),
      failed: (e) => current && setError(String(e)),
    });
    setLooking(id);
    return () => {
      current = false;
      downloads.cancel(id);
    };
  }, [pack.id, world.folder]);

  const possible = land?.choices.some((choice) => choice.chunks > 0);
  const chosen = land?.choices.find((choice) => choice.seconds === seconds);

  function start() {
    if (!chosen) return;
    downloads.run({
      label: `Making ${world.name} smaller`,
      pack,
      work: (onStep) => makeWorldSmaller(pack.id, world.folder, seconds, onStep),
      done: () => {
        props.onSmaller();
        props.onNotice({
          text: `${world.name} is smaller by ${size(chosen.bytes)}. The world as it was is one of its backups. Look around first, and delete that backup when nothing is missing. Until then it takes up space too.`,
          stay: true,
        });
      },
    });
    props.onClose();
  }

  return (
    <div className="smaller">
      <Dialog title={`Make ${world.name} smaller`} onClose={props.onBack}>
        {!land && !error && <Progress label="Looking for land where nobody was" step={step} />}
        {land && !possible && <p>There is no empty land to take out of this world.</p>}
        {land && possible && (
          <>
            <fieldset>
              <legend>Take out land where nobody was for longer than</legend>
              <div className="choices">
                {land.choices.map((choice) => (
                  <label key={choice.seconds} className="choice">
                    <input
                      type="radio"
                      name="visit"
                      checked={choice.seconds === seconds}
                      disabled={choice.chunks === 0}
                      onChange={() => setSeconds(choice.seconds)}
                    />
                    <strong>{visit(choice.seconds)}</strong>
                    <span>
                      {choice.chunks === 0
                        ? "Nothing to take out"
                        : `Makes it ${size(choice.bytes)} smaller, of ${size(world.size)}`}
                    </span>
                  </label>
                ))}
              </div>
            </fieldset>
            <p>
              The game makes this land again when someone goes there. After a change of Minecraft
              version or of mods that shape the world, it can look different.
            </p>
            <p className="careful">
              Land with used chests, signs, pets or portals stays. A small build of only plain blocks
              can be mistaken for empty land. The world as it is now is kept as a backup.
            </p>
          </>
        )}
        {error && (
          <p className="error" role="alert">
            <Problem text={error} />
          </p>
        )}
        <div className="buttons">
          <button onClick={props.onBack}>Cancel</button>
          <button className="primary" disabled={!chosen?.chunks} onClick={start}>
            Make smaller
          </button>
        </div>
      </Dialog>
    </div>
  );
}
