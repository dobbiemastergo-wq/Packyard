import type { Pack, Step } from "../api";

type OnStep = (step: Step) => void;

/** Something that takes a while, such as an install or an update. */
export interface Task<T> {
  /** What is going on, such as "Adding Sodium". */
  label: string;
  /** The pack that is changed or checked. Not for something that makes a new pack. */
  pack?: Pack;
  icon?: string | null;
  /** Lets the page that started it find it back. */
  key?: string;
  /** Only looks at the pack, so playing doesn't have to wait for it. */
  check?: boolean;
  /**
   * "after": disappears from the list once it's finished. "until step": also stays
   * out of it until the first step, for work that starts with a question. "at
   * first": also stays out of it for a second, because it's usually done by then.
   */
  hide?: "after" | "until step" | "at first";
  work: (onStep: OnStep) => Promise<T>;
  /** What to do with the result, also when the page that started it is gone. */
  done?: (result: T) => unknown;
  /** Shows what went wrong. Without it, a notice does that. */
  failed?: (error: unknown) => void;
}

export interface Job {
  readonly id: number;
  readonly task: Readonly<Task<unknown>>;
  readonly state: "waiting" | "running" | "stopping" | "done" | "failed";
  readonly hidden: boolean;
  readonly step: Step | null;
  readonly error: string | null;
  /** The pack it was for, or that it made. */
  readonly packId: string | null;
}

/** Each runs several downloads itself, so more at once wouldn't be faster. */
const AT_ONCE = 3;
const KEEP = 20;
const SHOW_AFTER = 1000;

export const isActive = (job: Job) => job.state !== "done" && job.state !== "failed";

/** Something is lost when Packyard closes now. Not so for work that only looks. */
export const stopsWhenClosed = (job: Job) => isActive(job) && !job.hidden && !job.task.check;

/**
 * Runs work in the order it was started. What is for the same pack runs one after
 * the other, because each piece builds on the one before it.
 */
export class Queue {
  #jobs: readonly Job[] = [];
  #next = 1;
  #listeners = new Set<() => void>();
  #steps = new Map<number, OnStep>();
  /** Set by the app, to tell the player that something failed. */
  onFailure: (error: unknown) => void = () => {};
  /** Called when work that was in the list is over, with how long it took. Not when stopped. */
  onFinished: (task: Readonly<Task<unknown>>, failed: boolean, ms: number) => void = () => {};
  /** Since when each running job has been in the list. */
  #since = new Map<number, number>();

  /** `stop` stops running work, by the function that it reports its steps to. */
  constructor(private stop: (onStep: OnStep) => Promise<void>) {}

  /** Newest last. The list is replaced by another one whenever something changes. */
  get jobs() {
    return this.#jobs;
  }

  subscribe = (listener: () => void) => {
    this.#listeners.add(listener);
    return () => void this.#listeners.delete(listener);
  };

  #set(jobs: readonly Job[]) {
    this.#jobs = jobs;
    for (const listener of [...this.#listeners]) listener();
  }

  #change(id: number, change: Partial<Job>) {
    this.#set(this.#jobs.map((job) => (job.id === id ? { ...job, ...change } : job)));
  }

  #find = (id: number) => this.#jobs.find((job) => job.id === id);

  /** Returns a number to cancel it with. */
  run<T>(task: Task<T>): number {
    const id = this.#next++;
    const job: Job = {
      id,
      task: task as Task<unknown>,
      state: "waiting",
      hidden: task.hide === "until step" || task.hide === "at first",
      step: null,
      error: null,
      packId: task.pack?.id ?? null,
    };
    this.#set([...this.#jobs, job]);
    if (task.hide === "at first") {
      setTimeout(() => this.#find(id) && this.#change(id, { hidden: false }), SHOW_AFTER);
    }
    this.#startNext();
    return id;
  }

  #startNext() {
    const busy = new Set<string>();
    let running = 0;
    for (const job of this.#jobs.filter(isActive)) {
      const pack = job.task.pack?.id;
      const free = !pack || !busy.has(pack);
      if (pack) busy.add(pack);
      // Questions to the player and Play don't wait for a turn.
      const counts = job.task.hide !== "until step" && job.task.hide !== "at first";
      if (job.state !== "waiting") {
        if (counts) running++;
      } else if (free && (!counts || running < AT_ONCE)) {
        if (counts) running++;
        void this.#start(job);
      }
    }
  }

  async #start({ id, task }: Job) {
    const onStep = (step: Step) => {
      // Not counting the question it may have started with.
      if (task.hide === "until step" && this.#find(id)?.hidden) this.#since.set(id, Date.now());
      this.#change(id, { step, hidden: false });
    };
    this.#since.set(id, Date.now());
    this.#steps.set(id, onStep);
    this.#change(id, { state: "running" });
    try {
      const result = await task.work(onStep);
      try {
        // First, so that the page already knows about it when this job is over.
        await task.done?.(result);
      } catch (error) {
        this.onFailure(error);
      }
      this.#finish(id, { state: "done", packId: madePack(result) ?? task.pack?.id ?? null });
    } catch (error) {
      if (this.#find(id)?.state === "stopping") {
        this.#remove(id);
      } else {
        this.#finish(id, { state: "failed", error: String(error) });
        (task.failed ?? this.onFailure)(error);
      }
    } finally {
      this.#steps.delete(id);
      this.#since.delete(id);
      this.#startNext();
    }
  }

  #finish(id: number, change: Partial<Job>) {
    const job = this.#find(id);
    if (job && !job.hidden && !job.task.check) {
      const ms = Date.now() - (this.#since.get(id) ?? Date.now());
      this.onFinished(job.task, change.state === "failed", ms);
    }
    // Still hidden means that nothing was done, such as when no file was chosen.
    if (!job || job.hidden || (job.task.hide && job.task.hide !== "until step")) {
      return this.#remove(id);
    }
    this.#change(id, change);
    const old = this.#jobs.filter((job) => !isActive(job)).slice(0, -KEEP);
    if (old.length) this.#set(this.#jobs.filter((job) => !old.includes(job)));
  }

  #remove(id: number) {
    this.#set(this.#jobs.filter((job) => job.id !== id));
  }

  /** Does nothing if it's already finished, or can't be stopped anymore. */
  cancel(id: number) {
    const job = this.#find(id);
    if (job?.state === "waiting") {
      this.#remove(id);
      this.#startNext();
    } else if (job?.state === "running") {
      this.#change(id, { state: "stopping" });
      const onStep = this.#steps.get(id);
      if (onStep) this.stop(onStep).catch(this.onFailure);
    }
  }

  retry(id: number) {
    const job = this.#find(id);
    if (job?.state !== "failed") return;
    this.#remove(id);
    this.run(job.task);
  }

  /** Takes a failure out of the list once something else has made up for it. */
  dismiss(id: number) {
    if (this.#find(id)?.state === "failed") this.#remove(id);
  }

  clearFinished() {
    this.#set(this.#jobs.filter(isActive));
  }

  /** Cancels everything for a pack, and waits until nothing of it runs anymore. */
  async cancelAll(pack: string) {
    for (const job of this.#jobs) if (job.task.pack?.id === pack) this.cancel(job.id);
    await this.until(() => !this.#jobs.some((job) => isActive(job) && job.task.pack?.id === pack));
  }

  until(condition: () => boolean) {
    return new Promise<void>((resolve) => {
      if (condition()) return resolve();
      const stop = this.subscribe(() => {
        if (!condition()) return;
        stop();
        resolve();
      });
    });
  }
}

/** Installing gives the new pack itself, and importing puts it in `pack`. */
function madePack(result: unknown): string | null {
  const { id, pack } = (result ?? {}) as { id?: unknown; pack?: { id?: unknown } };
  const found = pack?.id ?? id;
  return typeof found === "string" ? found : null;
}

/** The first change to this pack that isn't finished. */
export const changing = (jobs: readonly Job[], pack: string) =>
  jobs.find((job) => isActive(job) && !job.task.check && job.task.pack?.id === pack);
