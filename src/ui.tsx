import { createElement, type MouseEvent, type ReactNode, useEffect, useRef, useState } from "react";
import type { Step } from "./api";
import { isFinishing, stepText } from "./downloads/steps";
import { Glyph } from "./icons";

export function Icon({ url, title }: { url: string | null; title: string }) {
  const [broken, setBroken] = useState<string | null>(null);
  return url && url !== broken ? (
    <img className="icon" src={url} alt="" loading="lazy" onError={() => setBroken(url)} />
  ) : (
    <div className="icon blank" aria-hidden>
      {[...title][0]?.toUpperCase()}
    </div>
  );
}

const statusGlyphs = { safe: "check", careful: "warning", bad: "cross" } as const;

/** A short verdict, told apart by its symbol and words as well as its colour. */
export function Status({ kind, text }: { kind: keyof typeof statusGlyphs; text: string }) {
  return (
    <span className={`status ${kind}`}>
      <Glyph name={statusGlyphs[kind]} />
      {text}
    </span>
  );
}

/** A bar that says how far it is, or only moves when that isn't known. */
export const bar = (step: Step | null) =>
  step && !isFinishing(step) ? { value: step.done, max: step.total } : {};

const stepLabel = (label: string, step: Step | null) =>
  step?.total ? `${label} (${stepText(step)})` : label;

export function Progress({ label, step }: { label: string; step: Step | null }) {
  return (
    <div className="progress" role="status">
      <span>{stepLabel(label, step)}</span>
      <progress {...bar(step)} />
    </div>
  );
}

/** Progress inside a row of a list, so the rows around it stay where they are. */
export function RowProgress({ label, step }: { label: string; step: Step | null }) {
  return (
    <span role="status">
      {stepLabel(label, step)}
      <progress aria-label={label} {...bar(step)} />
    </span>
  );
}

/** Whether a field holds something the user typed, which closing would throw away. */
const typed = (fields: Map<HTMLInputElement | HTMLTextAreaElement, string>) =>
  [...fields].some(([field, was]) => field.isConnected && field.value !== was && field.value !== "");

/** A native dialog: it traps the keyboard focus, and closes with Escape or a click beside it.
    A click beside it does nothing while something the user typed would be lost, or while
    anything inside it has `data-keep`: for work that is running or choices not saved yet. */
export function Dialog(props: {
  title: string;
  onClose: () => void;
  /** For a click beside it, where that should do less than `onClose`. */
  onBeside?: () => void;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const pressedBeside = useRef(false);
  /** What each field said before the user first typed in it. */
  const fields = useRef(new Map<HTMLInputElement | HTMLTextAreaElement, string>());
  function isBeside({ clientX: x, clientY: y }: MouseEvent) {
    const { left, right, top, bottom } = ref.current!.getBoundingClientRect();
    return x < left || x > right || y < top || y > bottom;
  }
  useEffect(() => {
    const dialog = ref.current!;
    // Before the change, and so also before a paste or a deletion. A search isn't work.
    const remember = ({ target }: Event) => {
      const field =
        target instanceof HTMLTextAreaElement ||
        (target instanceof HTMLInputElement && target.type !== "search");
      if (field && !fields.current.has(target)) fields.current.set(target, target.value);
    };
    dialog.addEventListener("beforeinput", remember);
    dialog.showModal();
    return () => dialog.removeEventListener("beforeinput", remember);
  }, []);
  return (
    <dialog
      ref={ref}
      aria-label={props.title}
      onCancel={(e) => {
        e.preventDefault();
        props.onClose();
      }}
      onMouseDown={(e) => {
        // With a list open in it, a click beside it only closes that list.
        const list = [...ref.current!.querySelectorAll("select, [popover]")].some((part) =>
          part.matches(part.localName === "select" ? ":open" : ":popover-open"),
        );
        pressedBeside.current = !list && isBeside(e);
      }}
      onClick={(e) => {
        // Not when the mouse was dragged out of it. The keyboard clicks at 0, 0.
        const beside = e.target === ref.current && pressedBeside.current && isBeside(e);
        if (!beside || ref.current!.querySelector("[data-keep]") || typed(fields.current)) return;
        (props.onBeside ?? props.onClose)();
      }}
    >
      <h2>{props.title}</h2>
      {props.children}
    </dialog>
  );
}

/** Goes first in a select whose choices can be long, so that the chosen one ends in …
    instead of being cut off. */
export const Chosen = () => <button type="button">{createElement("selectedcontent")}</button>;

/** What comes after this in an error only helps someone who looks into it. */
const DETAILS = "\n\nDetails: ";

/** An error without its details, for where there is no room to show them. */
export const plainly = (error: string) => error.split(DETAILS)[0];

/** What went wrong, with the technical part only for who asks for it. */
export function Problem({ text }: { text: string }) {
  const [open, setOpen] = useState(false);
  const [plain, ...details] = text.split(DETAILS);
  if (details.length === 0) return plain;
  return (
    <>
      {plain}{" "}
      <button type="button" className="link" aria-expanded={open} onClick={() => setOpen(!open)}>
        Details
      </button>
      {open && <small className="technical">{details.join(" ")}</small>}
    </>
  );
}

export function Confirm(props: {
  title: string;
  text: string;
  action: string;
  onConfirm: () => void;
  onClose: () => void;
}) {
  return (
    <Dialog title={props.title} onClose={props.onClose}>
      <p>{props.text}</p>
      <div className="buttons">
        <button onClick={props.onClose}>Cancel</button>
        <button className="danger" onClick={props.onConfirm}>
          {props.action}
        </button>
      </div>
    </Dialog>
  );
}
