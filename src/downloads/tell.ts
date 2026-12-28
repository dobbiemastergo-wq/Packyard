import { getCurrentWindow, ProgressBarStatus } from "@tauri-apps/api/window";
import { isPermissionGranted, sendNotification } from "@tauri-apps/plugin-notification";
import { downloads } from "./downloads";
import { isActive, type Job } from "./queue";

/** Shorter than this, and whoever started it is probably still looking. */
export const LONG = 30_000;

const KEY = "tell-when-done";
export const tells = () => localStorage.getItem(KEY) !== "no";
export const saveTells = (on: boolean) => localStorage.setItem(KEY, on ? "yes" : "no");

/** Work that is worth showing outside the window. */
const counts = (job: Job) => !job.hidden && !job.task.check;

/**
 * How far everything together is, from 0 to 100, or "busy" when that isn't known.
 * `batch` keeps what was started since there was last nothing to do, so that the
 * bar doesn't jump back when one of several is done.
 */
export function barFor(jobs: readonly Job[], batch: Set<number>): number | "busy" | null {
  const listed = jobs.filter(counts);
  if (!listed.some(isActive)) {
    batch.clear();
    return null;
  }
  for (const job of listed) if (isActive(job)) batch.add(job.id);
  const all = listed.filter((job) => batch.has(job.id));
  if (all.every((job) => isActive(job) && !job.step?.total)) return "busy";
  const part = ({ step, ...job }: Job) =>
    !isActive(job as Job) ? 1 : step?.total ? Math.min(1, step.done / step.total) : 0;
  return Math.floor((all.reduce((sum, job) => sum + part(job), 0) / all.length) * 100);
}

/** Shows the progress on the taskbar, and says when long work is done. */
export function startTelling() {
  const window = getCurrentWindow();
  const batch = new Set<number>();
  let shown: number | "busy" | null = null;
  downloads.subscribe(() => {
    const bar = barFor(downloads.jobs, batch);
    if (bar === shown) return;
    shown = bar;
    window
      .setProgressBar(
        bar === null
          ? { status: ProgressBarStatus.None }
          : bar === "busy"
            ? { status: ProgressBarStatus.Indeterminate }
            : { status: ProgressBarStatus.Normal, progress: bar },
      )
      .catch(console.error);
  });
  downloads.onFinished = (task, failed, ms) => {
    if (ms < LONG || !tells()) return;
    void (async () => {
      // Nothing to say to someone who is looking at it.
      if ((await window.isFocused()) || !(await isPermissionGranted())) return;
      sendNotification({ title: failed ? "Didn't work" : "Done", body: task.label });
    })().catch(console.error);
  };
}
