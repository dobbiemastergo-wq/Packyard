/**
 * Opening and closing movement for what React puts on the page and takes away. React does
 * both at once, so this watches it: a new panel grows open, and one that is taken away
 * leaves a copy behind for a moment, which can't be used. Menus, lists to choose from and
 * folded text are still on the page when they close, so styles.css does those.
 */
const PANELS = [
  ".notice",
  ".progress",
  ".popup",
  ".drop-files",
  ".pick-bar",
  ".world-save",
  ".filters",
  ".error",
  ".empty",
  ".none",
  ".hint",
  ".seed-hint",
  ".careful",
  ".release-notes",
  ".world-warning",
  ".add-favourites",
  ".extras",
  ".log-cause",
  ".log-link",
  ".log-text",
  ".order",
  ".mod-panel",
  ".map-group",
  ".mod-in-pack",
  ".settings-more",
  ".sharing",
  ".content-group > .list",
  ".mod-group > .list",
  ".mod-setting > section",
  ".share",
  ".tool-options",
  ".ore-weight",
  ".tool-checks",
  ".art-split",
  ".new-world",
  ".float",
  ".chips",
  ".copy-worlds",
  ".with-worlds",
  ".whole-report",
  ".whole-warning",
  ".whole-choice",
  ".repair-list",
  ".update-list",
  ".crash",
  ".crash-note",
  ".culprit",
  ".held-back",
  ".missing",
  ".update-section",
  ".whole",
  ".removal",
  ".instead",
  ".verdict",
  ".shader-help",
  ".versions-for",
  ".trials",
  ".culprit-mods",
  ".speed",
  ".java",
  ".share-file",
  "details",
  "fieldset",
  "form",
].join(",");

/** Rows and cards. One that is removed closes, but not the many that a search leaves out. */
const ROWS = ".list > li, .grid > *";
const MOST_ROWS = 3;
let rows: HTMLElement[] = [];

const TIME = 240;
/** For what slides all the way: windows and popups. */
const SLIDE = 400;
const EASE = "cubic-bezier(0.4, 0, 0.2, 1)";

const moves = () =>
  typeof Element.prototype.animate === "function" &&
  !!window.matchMedia?.("(prefers-reduced-motion: no-preference)").matches;

/** From nothing to how it looks. Something over the page fades, anything in it unfolds. */
function frames(element: HTMLElement): Keyframe[] {
  const { position, translate } = getComputedStyle(element);
  if (position === "fixed" || position === "absolute") {
    // A message comes up from under the window, what hangs over the page from its side.
    const from = position === "fixed" ? "translateY(100vh)" : "translateX(100vw)";
    const moved = translate && translate !== "none" ? translate : "0px";
    return [
      { transform: from, translate: moved },
      { transform: "none", translate: moved },
    ];
  }
  const height = `${element.getBoundingClientRect().height}px`;
  const flat = { height: "0px", minHeight: "0px", marginBlock: "0px", paddingBlock: "0px" };
  return [
    { ...flat, borderBlockWidth: "0px", opacity: 0, overflow: "clip" },
    { height, opacity: 1, overflow: "clip" },
  ];
}

/** A popup slides further than a panel unfolds, so it takes longer. */
const time = (move: Keyframe[]) => (move.some((frame) => "transform" in frame) ? SLIDE : TIME);

/** Which page and tabs are open. */
const where = () =>
  [...document.querySelectorAll('.tabs [aria-pressed="true"], main h1')]
    .map((e) => e.textContent)
    .join("|");
/** As it was before the click or key press that is being handled. */
let before = "";

type Way = "left" | "right" | "";

/**
 * The side that what comes next is on: a tab further along is to the right, as is a page
 * that is opened. The way back is to the left.
 */
export function wayOf(target: EventTarget | null): Way {
  const button = target instanceof Element ? target.closest("button") : null;
  if (!button) return "";
  if (button.matches(".back, [data-back]")) return "left";
  const tabs = [...(button.closest(".tabs")?.querySelectorAll("button") ?? [])];
  const chosen = tabs.findIndex((tab) => tab.getAttribute("aria-pressed") === "true");
  if (chosen < 0 || tabs[chosen] === button) return "";
  return tabs.indexOf(button) > chosen ? "right" : "left";
}

const title = () => document.querySelector("main h1")?.textContent ?? "";

/** Sets the side that what comes next is on. */
function aim(way: Way, hurry = true) {
  const root = document.documentElement;
  if ((root.dataset.way ?? "") === way) return;
  // What is still on its way arrives first, or it would jump to the other side.
  for (const moving of hurry ? (document.getAnimations?.() ?? []) : []) {
    if (["arrive", "deal"].includes((moving as CSSAnimation).animationName)) moving.finish();
  }
  root.dataset.way = way;
}

function turn(event: Event) {
  const way = event.type === "click" ? wayOf(event.target) : "";
  aim(way);
  if (way) return;
  const was = title();
  // A click that opened another page, which only shows once it is there.
  setTimeout(() => {
    // What is there now has only just set off, so it isn't hurried.
    if (title() !== was) aim("right", false);
  });
}

/** A dialog is above the page, so its copy has to be too. */
function closeDialog(dialog: HTMLDialogElement) {
  // Some get their size from the element around them.
  const around = dialog.parentElement?.className ?? "";
  const scrolled = dialog.scrollTop;
  const copy = still(dialog);
  copy.removeAttribute("open");
  copy.popover = "manual";
  const holder = document.createElement("div");
  holder.className = around;
  holder.append(copy);
  document.body.append(holder);
  copy.showPopover();
  copy.scrollTop = scrolled;
  setTimeout(() => holder.remove(), SLIDE);
}

/** A copy that only shows: nothing finds it or can use it. */
export function still(element: HTMLElement) {
  const copy = element.cloneNode(true) as HTMLElement;
  for (const part of [copy, ...copy.querySelectorAll("[id], [name], [for], [aria-label], [aria-labelledby]")]) {
    for (const name of ["id", "name", "for", "aria-label", "aria-labelledby"]) {
      part.removeAttribute(name);
    }
  }
  // A copy forgets what was chosen in a list, and would show the first choice on its way out.
  const lists = element.querySelectorAll("select");
  copy.querySelectorAll("select").forEach((list, at) => (list.value = lists[at]!.value));
  copy.classList.add("leaving");
  copy.inert = true;
  copy.ariaHidden = "true";
  return copy;
}

function closing(element: HTMLElement) {
  const dialog = element.matches("dialog[open]")
    ? element
    : element.querySelector<HTMLElement>("dialog[open]");
  if (dialog) {
    closeDialog(dialog as HTMLDialogElement);
  } else if (element.matches(PANELS) || element.matches(ROWS)) {
    const move = frames(element).reverse();
    const copy = still(element);
    element.parentNode!.insertBefore(copy, element);
    const gone = () => copy.remove();
    // What goes because another page or tab opens didn't close.
    queueMicrotask(() => where() !== before && gone());
    copy.animate(move, { duration: time(move), easing: EASE, fill: "forwards" }).onfinish = gone;
    // A window that isn't shown doesn't run animations.
    setTimeout(gone, SLIDE * 2);
    if (!element.matches(ROWS)) return;
    if (rows.length === 0) {
      queueMicrotask(() => {
        if (rows.length > MOST_ROWS) for (const row of rows) row.remove();
        rows = [];
      });
    }
    rows.push(copy);
  }
}

/**
 * What isn't slid in when it shows up: it moves by itself, is drawn again all the time, or is
 * a whole part of the window.
 */
const STILL = ".bar, main, dialog, [popover], option, canvas, .marker, .leaving";

/** Anything else that turns up, such as a button or a line of text, slides in from the side. */
/** `changing` is for what was there already, so styles.css does not move it again. */
function popsUp(node: Element, changing = false) {
  if (!document.body.contains(node) || node.closest(".marker, .leaving") || node.matches(STILL)) return false;
  if (node.querySelector("dialog")) return false;
  // Not twice: not what styles.css moves, nor what comes along with something that moves.
  if (!changing && getComputedStyle(node).animationName !== "none") return false;
  if (node.getAnimations().some((a) => a.playState === "running")) return false;
  for (let around = node.parentElement; around; around = around.parentElement) {
    if (around.getAnimations().some((a) => a.playState === "running")) return false;
  }
  return true;
}

/** Slides in from a little to the right. What it has of its own stays. */
const slip = (element: Element) =>
  element.animate([{ opacity: 0, translate: "24px 0", offset: 0 }], { duration: TIME, easing: EASE });

/** When each part last changed, to tell a change from something that keeps changing. */
const changedAt = new WeakMap<Element, number>();
const KEEPS = 600;

/** A word, a number, a drawing or a picture that became something else slides in anew. */
export function changed(records: Pick<MutationRecord, "type" | "target" | "addedNodes">[]) {
  const parts = new Set<Element>();
  for (const { type, target, addedNodes } of records) {
    const element = target instanceof Element ? target : target.parentElement;
    if (!element) continue;
    // What is drawn as a whole moves as a whole.
    const drawing = element.closest("svg");
    if (drawing) {
      if (type !== "attributes") parts.add(drawing);
    } else if (type === "childList") {
      if ([...addedNodes].some((node) => node.nodeType === Node.TEXT_NODE)) parts.add(element);
    } else {
      parts.add(element);
    }
  }
  const now = performance.now();
  for (const part of parts) {
    const last = changedAt.get(part) ?? -KEEPS;
    changedAt.set(part, now);
    if (now - last >= KEEPS && moves() && popsUp(part, true)) slip(part);
  }
}

/** Only appears: for what has its own place on a map, which must not be seen to move. */
const fade = (element: Element) =>
  element.animate([{ opacity: 0, offset: 0 }], { duration: SLIDE, easing: EASE });

/** For what is painted anew, which nothing above can see. A map stays where it is. */
export function redrawn(canvas: Element, map = false) {
  const last = changedAt.get(canvas) ?? -KEEPS;
  const now = performance.now();
  changedAt.set(canvas, now);
  if (now - last >= KEEPS && moves()) (map ? fade : slip)(canvas);
}

function opening(node: Node) {
  if (!(node instanceof HTMLElement || node instanceof SVGSVGElement) || !node.isConnected) return;
  if (!moves()) return;
  if (node instanceof HTMLElement && node.matches(PANELS)) {
    const move = frames(node);
    node.animate(move, { duration: time(move), easing: EASE });
  } else if (node instanceof HTMLElement && node.matches(".marker")) {
    fade(node);
  } else if (popsUp(node)) {
    slip(node);
  }
}

export function startMotion() {
  new MutationObserver(changed).observe(document.body, {
    subtree: true,
    childList: true,
    characterData: true,
    attributeFilter: ["src"],
  });
  // A picture shows up when it has loaded, which is often after what it is in.
  window.addEventListener(
    "load",
    ({ target }) => {
      if (target instanceof HTMLImageElement && moves() && popsUp(target)) slip(target);
    },
    true,
  );
  const note = (event: Event) => {
    before = where();
    turn(event);
    // Once the new page is there, what goes after it did close.
    setTimeout(() => (before = where()));
  };
  for (const event of ["click", "keydown"]) window.addEventListener(event, note, true);
  const { appendChild, insertBefore, removeChild } = Node.prototype;
  Node.prototype.appendChild = function <T extends Node>(node: T) {
    const fresh = !node.isConnected;
    appendChild.call(this, node);
    if (fresh) opening(node);
    return node;
  };
  Node.prototype.insertBefore = function <T extends Node>(node: T, next: Node | null) {
    // React also moves what is already there, which isn't opening.
    const fresh = !node.isConnected;
    insertBefore.call(this, node, next);
    if (fresh && !(node instanceof Element && node.classList.contains("leaving"))) opening(node);
    return node;
  };
  Node.prototype.removeChild = function <T extends Node>(node: T) {
    if (node instanceof HTMLElement && node.isConnected && node.parentNode === this && moves()) {
      // Our own copies are taken away with `remove`, which doesn't come through here.
      closing(node);
    }
    removeChild.call(this, node);
    return node;
  };
}
