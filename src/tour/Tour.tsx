import { useState } from "react";
import { Dialog } from "../ui";

const KEY = "tour seen";

export const steps = [
  {
    title: "Your packs",
    text: "A pack is Minecraft with its own mods, settings and worlds. Make one, import one, or find one under Find packs. Press Play to start it.",
  },
  {
    title: "Join a server",
    text: "Find packs has a Servers tab. Adding a server makes a pack with what it needs, with the server already in its list.",
  },
  {
    title: "Keep your worlds safe",
    text: "Worlds that changed are backed up before and after you play. You can bring back a whole world or one area, or save a world as a zip for a friend.",
  },
  {
    title: "Skins and capes",
    text: "Under Skins you can make a skin, pick a ready-made one or copy a player's, and try a cape on it.",
  },
  {
    title: "When something goes wrong",
    text: "Packyard explains a crash at the top of the pack. Under a pack's logs, Get a link makes a page to send to whoever is helping you.",
  },
  {
    title: "News",
    text: "News shows what Mojang announces. When a new Minecraft comes out it gets a dot, and you can check which packs are ready for it.",
  },
];

/** Whether to offer it, and what to do once it was offered. */
export function useTourOffer() {
  const [offered, setOffered] = useState(() => localStorage.getItem(KEY) === null);
  const done = () => {
    localStorage.setItem(KEY, "1");
    setOffered(false);
  };
  return { offered, done };
}

/** A line above the packs that doesn't get in the way. */
export function TourOffer(props: { onStart: () => void; onDismiss: () => void }) {
  return (
    <div className="tour-offer" role="region" aria-label="Tour">
      <span>New here, or after an update? See what Packyard can do.</span>
      <button onClick={props.onStart}>Take the tour</button>
      <button className="quiet" onClick={props.onDismiss}>
        No thanks
      </button>
    </div>
  );
}

export function Tour({ onClose }: { onClose: () => void }) {
  const [at, setAt] = useState(0);
  const step = steps[at];
  const last = at === steps.length - 1;
  return (
    <Dialog title={step.title} onClose={onClose}>
      <p aria-live="polite">{step.text}</p>
      <p className="none">
        {at + 1} of {steps.length}
      </p>
      <div className="buttons">
        {at > 0 && <button onClick={() => setAt(at - 1)}>Back</button>}
        <button className="primary" onClick={last ? onClose : () => setAt(at + 1)}>
          {last ? "Done" : "Next"}
        </button>
      </div>
    </Dialog>
  );
}
