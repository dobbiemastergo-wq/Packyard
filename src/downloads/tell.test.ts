import { expect, test, vi } from "vitest";
import { Queue } from "./queue";
import { barFor } from "./tell";

const nothing = async () => {};

test("the taskbar bar covers everything that was started, without jumping back", async () => {
  const queue = new Queue(nothing);
  const batch = new Set<number>();
  const steps: ((step: { done: number; total: number }) => void)[] = [];
  const ends: (() => void)[] = [];
  const work = (onStep: (typeof steps)[number]) =>
    new Promise<void>((end) => {
      steps.push(onStep);
      ends.push(end);
    });
  expect(barFor(queue.jobs, batch)).toBe(null);
  queue.run({ label: "one", work });
  queue.run({ label: "two", work });
  expect(barFor(queue.jobs, batch)).toBe("busy");
  steps[0]({ done: 1, total: 2 });
  expect(barFor(queue.jobs, batch)).toBe(25);
  ends[0]();
  await queue.until(() => queue.jobs[0].state === "done");
  expect(barFor(queue.jobs, batch)).toBe(50);
  ends[1]();
  await queue.until(() => queue.jobs[1].state === "done");
  expect(barFor(queue.jobs, batch)).toBe(null);
});

test("finished work is told about, stopped work and checks are not", async () => {
  vi.useFakeTimers();
  const queue = new Queue(nothing);
  const told: [string, boolean, number][] = [];
  queue.onFinished = (task, failed, ms) => told.push([task.label, failed, ms]);
  const after = (ms: number) => () => new Promise<void>((end) => setTimeout(end, ms));
  queue.run({ label: "install", work: after(40_000) });
  queue.run({ label: "check", check: true, work: after(40_000) });
  const stopped = queue.run({ label: "stopped", work: () => Promise.reject(new Error("stop")) });
  queue.cancel(stopped);
  queue.run({ label: "broken", work: async () => Promise.reject(new Error("no")) });
  await vi.advanceTimersByTimeAsync(40_000);
  expect(told).toEqual([
    ["broken", true, 0],
    ["install", false, 40_000],
  ]);
  vi.useRealTimers();
});
