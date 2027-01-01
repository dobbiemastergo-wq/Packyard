import { useState } from "react";
import type { Pack } from "../api";
import { Glyph } from "../icons";
import { bar, Icon, Problem, Progress, RowProgress } from "../ui";
import { downloads, useJobs } from "./downloads";
import "./downloads.css";
import { isActive, type Job } from "./queue";
import { isFinishing, stepText } from "./steps";

/** The button at the top of the app, with the list that it opens. */
export function Downloads(props: { packs: Pack[]; onOpen: (id: string) => void }) {
  // Stays once it has been shown: taken away as it closes, the box would shrink to nothing first.
  const [opened, setOpened] = useState(false);
  const jobs = useJobs().filter((job) => !job.hidden);
  const active = jobs.filter(isActive).length;
  const failed = jobs.some((job) => job.state === "failed");
  return (
    <>
      <button
        className="downloads-button"
        popoverTarget="downloads"
        aria-label={active > 0 ? `Downloads, ${active} busy` : "Downloads"}
      >
        <Glyph name="import" />
        <span className="wide">Downloads</span>
        {active > 0 ? (
          <span className="badge">{active}</span>
        ) : (
          failed && <span className="badge bad">!</span>
        )}
      </button>
      <section
        id="downloads"
        popover="auto"
        className="downloads"
        aria-label="Downloads"
        onToggle={(event) => event.newState === "open" && setOpened(true)}
      >
        {opened && (
          <>
            <div className="heading">
              <h2>Downloads</h2>
              {jobs.length > active && (
                <button className="quiet" onClick={() => downloads.clearFinished()}>
                  Clear finished
                </button>
              )}
            </div>
            {jobs.length === 0 && <p>Installs and updates show up here.</p>}
            <ul>
              {/* What is busy comes first, and then what finished last. */}
              {[...jobs.filter(isActive), ...jobs.filter((job) => !isActive(job)).reverse()].map(
                (job) => {
                  const pack = props.packs.find((p) => p.id === job.packId);
                  return <Row key={job.id} job={job} pack={pack} onOpen={props.onOpen} />;
                },
              )}
            </ul>
          </>
        )}
      </section>
    </>
  );
}

function state({ state, step, error }: Job) {
  if (state === "waiting") return "Waiting for its turn";
  if (state === "stopping") return "Cancelling…";
  if (state === "done") return "Done";
  if (state === "failed") return error;
  if (!step?.total) return "Busy";
  return isFinishing(step) ? "Finishing up" : stepText(step);
}

function Row(props: { job: Job; pack?: Pack; onOpen: (id: string) => void }) {
  const { job, pack } = props;
  const { label, icon } = job.task;
  return (
    <li className={job.state}>
      <Icon url={icon ?? null} title={pack?.name ?? label} />
      <div className="what">
        <strong>{label}</strong>
        <span>
          <Problem text={[pack?.name, state(job)].filter(Boolean).join(" · ")} />
        </span>
        {isActive(job) && job.state !== "waiting" && (
          <progress aria-label={label} {...bar(job.step)} />
        )}
      </div>
      {isActive(job) ? (
        <button
          className="quiet round"
          aria-label={`Cancel ${label}`}
          title="Cancel"
          disabled={job.state === "stopping"}
          onClick={() => downloads.cancel(job.id)}
        >
          <Glyph name="cross" />
        </button>
      ) : job.state === "failed" ? (
        <button aria-label={`Try again: ${label}`} onClick={() => downloads.retry(job.id)}>
          Try again
        </button>
      ) : (
        pack && (
          <button
            aria-label={`Open ${pack.name}`}
            popoverTarget="downloads"
            popoverTargetAction="hide"
            onClick={() => props.onOpen(pack.id)}
          >
            Open
          </button>
        )
      )}
    </li>
  );
}

/** Progress of packs that aren't in the library yet. */
export function NewPacks() {
  const jobs = useJobs().filter((job) => isActive(job) && !job.hidden && !job.task.pack);
  return jobs.map((job) => <Progress key={job.id} label={job.task.label} step={job.step} />);
}

/** Progress of one job, inside the row that it was started from. */
export function JobProgress({ job }: { job: Job }) {
  const { label } = job.task;
  if (job.state === "waiting") return <span role="status">Waiting for its turn</span>;
  return <RowProgress label={job.state === "stopping" ? "Cancelling" : label} step={job.step} />;
}
