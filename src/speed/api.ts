import { invoke } from "@tauri-apps/api/core";

export interface SlowMod {
  title: string;
  path: string;
  /** The percentage of the time drawing the picture that it took. */
  draws: number;
  /** The same for running the world. */
  world: number;
}

export interface SpeedRun {
  at: number;
  fps: number;
  /** During the slowest moments. */
  low: number;
  mods: SlowMod[];
  /** Compared with the measurement before this one. */
  added: string[];
  removed: string[];
  updated: string[];
}

/** Watches the running game for a minute. */
export const measureSpeed = (id: string) => invoke<SpeedRun>("measure_speed", { id });
export const stopMeasuring = (id: string) => invoke<void>("stop_measuring", { id });
/** The newest first. */
export const speedRuns = (id: string) => invoke<SpeedRun[]>("speed_runs", { id });
