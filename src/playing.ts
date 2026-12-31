import { useSyncExternalStore } from "react";
import * as api from "./api";
import { GAME_ENDED } from "./crash/Crash";

const CHECK_EVERY = 2000;

/**
 * The packs whose game is running, also when it was started elsewhere. Looking for
 * them is work for the PC, so all Play buttons share one check.
 */
let running: readonly string[] = [];
const listeners = new Set<() => void>();
let timer: ReturnType<typeof setTimeout>;
/** Goes up when checking starts or stops, so that an old answer is ignored. */
let round = 0;

function set(now: readonly string[]) {
  const ended = running.filter((id) => !now.includes(id));
  if (!ended.length && now.every((id) => running.includes(id))) return;
  running = now;
  for (const listener of [...listeners]) listener();
  if (ended.length) window.dispatchEvent(new CustomEvent(GAME_ENDED, { detail: ended }));
}

async function check(mine: number) {
  // If a check fails, keep what we knew and try again.
  const now = await api.playing().catch(() => null);
  if (mine !== round) return;
  if (now) set(now);
  timer = setTimeout(() => void check(mine), CHECK_EVERY);
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  if (listeners.size === 1) void check(++round);
  return () => {
    listeners.delete(listener);
    if (listeners.size) return;
    round++;
    clearTimeout(timer);
  };
}

export const usePlaying = (id: string) =>
  useSyncExternalStore(subscribe, () => running.includes(id));

/**
 * Keeps looking, whatever page is open, and hears the packs whose game has stopped.
 * Returns what ends it.
 */
export function onGamesEnded(hear: (ids: string[]) => void) {
  const listener = (event: Event) => hear((event as CustomEvent<string[]>).detail);
  window.addEventListener(GAME_ENDED, listener);
  const unsubscribe = subscribe(() => {});
  return () => {
    window.removeEventListener(GAME_ENDED, listener);
    unsubscribe();
  };
}

/** Looks right away, for when a game was just started. */
export function lookNow() {
  if (!listeners.size) return;
  clearTimeout(timer);
  void check(++round);
}

/** Shows it right away after stopping a game, instead of at the next check. */
export const stopped = (id: string) => set(running.filter((other) => other !== id));
