import { useEffect, useRef, useState } from "react";

const TIME = 450;

const moves = () => !!window.matchMedia?.("(prefers-reduced-motion: no-preference)").matches;

/** These numbers, but getting to new ones bit by bit. At first they rise from nothing. */
export function useGlide(to: number[], from = 0): number[] {
  const [shown, setShown] = useState(() => (moves() ? to.map(() => from) : to));
  const now = useRef(shown);
  const key = to.join();

  useEffect(() => {
    const show = (next: number[]) => setShown((now.current = next));
    const start = now.current;
    if (!moves()) return show(to);
    let began: number | undefined;
    let frame = requestAnimationFrame(function step(time) {
      began ??= time;
      const done = Math.min(1, (time - began) / TIME);
      const eased = 1 - (1 - done) ** 3;
      show(to.map((end, i) => (start[i] ?? from) + (end - (start[i] ?? from)) * eased));
      if (done < 1) frame = requestAnimationFrame(step);
    });
    return () => cancelAnimationFrame(frame);
  }, [key]);

  return shown.length === to.length ? shown : to;
}
