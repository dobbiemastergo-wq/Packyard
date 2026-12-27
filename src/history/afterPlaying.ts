import type { Pack } from "../api";
import { downloads } from "../downloads/downloads";
import { isActive } from "../downloads/queue";
import { backUpPlayed, caughtUp, missedBackups } from "./api";

/** Backs up the worlds of a pack that was played. `onProblem` hears it if that fails. */
export function backUpAfter(pack: Pack, onProblem?: () => void) {
  return downloads.run({
    label: `Backing up the worlds of ${pack.name}`,
    pack,
    hide: "at first",
    work: async (onStep) => {
      const problem = await backUpPlayed(pack.id, "after", onStep);
      if (!problem) return;
      onProblem?.();
      throw problem;
    },
  });
}

/**
 * Backs up what was played while Packyard was closed. If that fails, the next start
 * tries again. Not after the player cancelled it.
 */
export async function catchUp(packs: Pack[]) {
  const { packs: missed, at } = await missedBackups();
  let failed = false;
  const jobs = packs
    .filter((pack) => missed.includes(pack.id))
    .map((pack) => backUpAfter(pack, () => (failed = true)));
  await downloads.until(() => !downloads.jobs.some((job) => jobs.includes(job.id) && isActive(job)));
  if (!failed) await caughtUp(at);
}
