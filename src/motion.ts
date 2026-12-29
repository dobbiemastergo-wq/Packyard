/**
 * Opening and closing movement for what React puts on the page and takes away. React does
 * both at once, so this watches it: a new panel grows open, and one that is taken away
 * leaves a copy behind for a moment, which can't be used. Menus, lists to choose from and
 * folded text are still on the page when they close, so styles.css does those.
 */
const PANELS = [
  ".notice",
  ".progress",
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
/** For what fades in place, and how long a closed window is kept. */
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
    const from = position === "fixed" ? "translateY(100%)" : "translateX(24px)";
    const moved = translate && translate !== "none" ? translate : "0px";
    return [
      { transform: from, translate: moved, opacity: 0 },
      { transform: "none", translate: moved, opacity: 1 },
    ];
  }
  const height = `${element.getBoundingClientRect().height}px`;
  const flat = { height: "0px", minHeight: "0px", marginBlock: "0px", paddingBlock: "0px" };
  return [
    { ...flat, borderBlockWidth: "0px", opacity: 0, overflow: "clip" },
    { height, opacity: 1, overflow: "clip" },
  ];
}

/** What is chosen from, where choosing changes what is shown. */
const CHOICES = ".tabs, .switch, .skin-grid";

/** Which page and tabs are open, and what is chosen in its lists. */
const where = () =>
  [...document.querySelectorAll(`:is(${CHOICES}) [aria-pressed="true"], main h1, main select`)]
    .filter((e) => !e.closest(".leaving"))
    .map((e) => (e instanceof HTMLSelectElement ? e.value : e.textContent))
    .join("|");
/** As it was before the click or key press that is being handled. */
let before = "";

type Way = "left" | "right" | "up" | "down" | "";

/**
 * The side that what comes next is on: a tab further along is to the right, or below in a
 * list that goes down, as is a page that is opened to the right. The way back is to the left.
 */
export function wayOf(target: EventTarget | null): Way {
  const button = target instanceof Element ? target.closest("button") : null;
  if (!button) return "";
  if (button.matches(".back, [data-back], .brand")) return "left";
  const tabs = [...(button.closest(CHOICES)?.querySelectorAll("button") ?? [])];
  const chosen = tabs.find((tab) => tab.getAttribute("aria-pressed") === "true");
  if (!chosen || chosen === button) return "";
  const from = chosen.getBoundingClientRect();
  const to = button.getBoundingClientRect();
  const further = tabs.indexOf(button) > tabs.indexOf(chosen);
  if (Math.abs(to.top - from.top) > from.height / 2) return to.top > from.top ? "down" : "up";
  return further ? "right" : "left";
}

/** The side of a choice from a list that drops down, which goes by the order in it. */
export const wayInList = (from: number, to: number): Way => (to > from ? "down" : to < from ? "up" : "");

const title = () =>
  [...document.querySelectorAll("main h1")].find((e) => !e.closest(".leaving"))?.textContent ?? "";

/** What is on its way arrives at once, or it would jump when the next move starts. */
function arrive() {
  for (const moving of document.getAnimations?.() ?? []) {
    if (["arrive", "deal"].includes((moving as CSSAnimation).animationName)) moving.finish();
  }
}

/** How long after going to another side what turns up still travels from there. */
const TRAVEL = 1000;
let travelled: ReturnType<typeof setTimeout> | undefined;

/** Lets styles.css bring in what turns up next from all the way to the side. */
function travel() {
  const root = document.documentElement;
  root.dataset.far = "";
  clearTimeout(travelled);
  travelled = setTimeout(() => delete root.dataset.far, TRAVEL);
}

/** Sets the side that what comes next is on. */
function aim(way: Way, hurry = true) {
  const root = document.documentElement;
  if (way === "left" || way === "right") travel();
  if ((root.dataset.way ?? "") === way) return;
  const was = root.dataset.way;
  if (hurry) arrive();
  root.dataset.way = way;
  // Going up or down, styles.css leaves the parts of the page without an animation. Giving it
  // back starts it anew, which would bring in a page that is already there.
  if (was === "up" || was === "down") arrive();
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
  // Nor does it keep what was painted, so that is painted again.
  const paintings = element.querySelectorAll("canvas");
  copy.querySelectorAll("canvas").forEach((canvas, at) => canvas.getContext("2d")?.drawImage(paintings[at]!, 0, 0));
  copy.classList.add("leaving");
  copy.inert = true;
  copy.ariaHidden = "true";
  return copy;
}

/** Where everything was before the click or key press that is being handled. */
let places: WeakMap<Element, DOMRect> | null = null;
/** What it has put on the page. */
let added: HTMLElement[] = [];
/** How long a page takes to leave, which is as long as the next one takes to arrive. */
const LEAVE = 550;
const GLIDE = "cubic-bezier(0.2, 0.8, 0.2, 1)";

/** Where something starts that comes from the `way` side. */
function side(way: string) {
  if (way === "left") return "-100vw 0";
  if (way === "up") return "0 -100vh";
  if (way === "down") return "0 100vh";
  return "100vw 0";
}
const OTHER: Record<string, string> = { left: "right", right: "left", up: "down", down: "up" };

/**
 * Where something is swapped without the page around it moving: the room that the larger of
 * the old and the new takes. Both travel its length, one right behind the other, and show
 * only inside it, so neither goes over what stays and no hole opens between them.
 */
export type Pane = { left: number; top: number; width: number; height: number };
const GAP = 16;

/** The room for what was there (`old`) and what takes its place (`next`). */
export function paneFor(old: DOMRect[], next: DOMRect[]): Pane | null {
  const around = (all: DOMRect[]) => {
    const shown = all.filter((r) => r.width && r.height);
    if (!shown.length) return null;
    const left = Math.min(...shown.map((r) => r.left));
    const top = Math.min(...shown.map((r) => r.top));
    const width = Math.max(...shown.map((r) => r.right)) - left;
    return { left, top, width, height: Math.max(...shown.map((r) => r.bottom)) - top };
  };
  const [was, is] = [around(old), around(next)];
  if (!was || !is) return was ?? is;
  return {
    left: Math.min(was.left, is.left),
    top: Math.min(was.top, is.top),
    width: Math.max(was.width, is.width),
    height: Math.max(was.height, is.height),
  };
}

/**
 * One end of a move inside a pane: how far off its place something at `at` is, which is
 * `steps` times the length of the pane towards `way`, and what of it shows there.
 */
export function inPane(pane: Pane, at: DOMRect, way: string, steps: number): Keyframe {
  const upright = way === "up" || way === "down";
  const sign = way === "up" || way === "left" ? -1 : 1;
  const off = steps * sign * ((upright ? pane.height : pane.width) + GAP);
  const [x, y] = upright ? [0, off] : [off, 0];
  // The other two sides are left room for a shadow.
  const top = upright ? pane.top - (at.top + y) : -40;
  const bottom = upright ? at.bottom + y - (pane.top + pane.height) : -40;
  const left = upright ? -40 : pane.left - (at.left + x);
  const right = upright ? -40 : at.right + x - (pane.left + pane.width);
  return { translate: `${x}px ${y}px`, clipPath: `inset(${top}px ${right}px ${bottom}px ${left}px round 16px)` };
}

/** Where what the click took away was. */
let removed: DOMRect[] = [];
/** The pane of the click, once it has been measured. */
let measured: Pane | null | undefined;

const paneOfClick = () =>
  (measured ??= paneFor(
    removed,
    added.filter((part) => part.isConnected && !part.closest(".leaving")).map((part) => part.getBoundingClientRect()),
  ));

/** Up and down is only ever within a page, and so is what is shown beside its choices. */
const swaps = (element: Element, way: string) =>
  way === "up" || way === "down" || element.matches(".skin-details");

/**
 * The side that what takes something's place comes from. A click that only showed afterwards
 * to open something has set none yet, and what it opens is to the right.
 */
function cameFrom() {
  const root = document.documentElement;
  if (!root.dataset.way) {
    root.dataset.way = "right";
    travel();
  }
  return root.dataset.way;
}

/** Set while what a choice from a list that drops down changes is put on the page. */
let fromList = false;

/** A page, what is directly on it, and what holds cards travel all the way. The rest stays near. */
const travels = (element: Element) =>
  element.matches("main, .grid, .tool-grid, .page-tabs ~ *") ||
  !!element.parentElement?.matches("main") ||
  !!element.querySelector(".grid, .tool-grid, .tool-card, .news-item");

/** Where something starts that only moves a little, from the `way` side. */
function near(way: string) {
  if (way === "left") return "-24px 0";
  if (way === "up") return "0 -12px";
  if (way === "down") return "0 12px";
  return "24px 0";
}

/** What another page or tab takes the place of slides out on the other side. */
function leave(copy: HTMLElement, at: DOMRect) {
  if (fromList || !at.width || !at.height || at.bottom < 0 || at.top > window.innerHeight) return copy.remove();
  // What is swapped inside a part of a page just makes room for what takes its place.
  if (!swaps(copy, cameFrom()) && !travels(copy)) return copy.remove();
  for (const dialog of copy.querySelectorAll("dialog")) dialog.remove();
  Object.assign(copy.style, {
    position: "fixed",
    left: `${at.left}px`,
    top: `${at.top}px`,
    width: `${at.width}px`,
    height: `${at.height}px`,
    minHeight: "0",
    maxWidth: "none",
    margin: "0",
    zIndex: "5",
  });
  const from = cameFrom();
  const way = OTHER[from]!;
  const gone = () => copy.remove();
  const pane = swaps(copy, from) ? paneOfClick() : null;
  // In a pane it leaves as what comes in arrives: the same length, at the same time.
  const start = pane ? inPane(pane, at, way, 0) : { translate: "0 0" };
  const end = pane ? inPane(pane, at, way, 1) : { translate: side(way), opacity: 0 };
  copy.animate([start, end], {
    duration: LEAVE,
    easing: GLIDE,
    fill: "forwards",
  }).onfinish = gone;
  setTimeout(gone, LEAVE * 2);
}

/**
 * What a click put on a page or tab that it opened slides in, one part after another, the
 * one furthest from where it comes from first.
 */
function comeIn() {
  const parts = added.filter((part) => part.isConnected && !part.closest(".leaving"));
  const pane = where() === before ? null : paneOfClick();
  added = [];
  if (where() === before) return parts.forEach(opening);
  const way = cameFrom();
  const moving = (part: Element) => part.getAnimations().length > 0;
  // Not what moves already, comes along with something that does, or holds cards that do.
  const own = parts.filter((part) => {
    // A popup on a map never crosses the window, whatever else the click did.
    if (part.matches(".popup")) return opening(part), false;
    if (part.matches(STILL) || moving(part) || part.querySelector(".grid, .tool-grid, .news-item")) return false;
    for (let around = part.parentElement; around; around = around.parentElement) {
      if (parts.includes(around) || moving(around)) return false;
    }
    return !part.matches(".grid, .tool-grid");
  });
  if (way === "left" || way === "up") own.reverse();
  // Measured before any of them moves.
  const places = own.map((part) => part.getBoundingClientRect());
  own.forEach((part, at) => {
    const here = !fromList && pane && swaps(part, way) ? pane : null;
    if (!here && (fromList || !travels(part))) {
      part.animate([{ opacity: 0, translate: near(way) }, { opacity: 1, translate: "0 0" }], {
        duration: TIME,
        easing: EASE,
        fill: "backwards",
      });
      return;
    }
    const from = here ? inPane(here, places[at]!, way, 1) : { translate: side(way) };
    const to = here ? inPane(here, places[at]!, way, 0) : { translate: "0 0" };
    part.animate([from, to], {
      duration: LEAVE,
      // What shares a pane moves as one.
      delay: here ? 0 : Math.min(at, 4) * 40,
      easing: GLIDE,
      fill: "backwards",
    });
  });
}

/** A popup on a map moves only a little, to and from the side it hangs on. */
const AWAY = { opacity: 0, translate: "-12px 0" };
const POP_IN = 220;
const POP_OUT = 160;

function popIn(popup: HTMLElement) {
  const old = popup.parentElement?.querySelector<HTMLElement>(":scope > .popup.leaving");
  if (!old) return void popup.animate([{ ...AWAY, offset: 0 }], { duration: POP_IN, easing: GLIDE });
  // One takes another's place: the box stays, grows or shrinks, and only what it says is new.
  const from = old.offsetHeight;
  old.remove();
  const to = popup.offsetHeight;
  if (from !== to) {
    const tall = (height: number) => ({ height: `${height}px`, overflow: "clip" });
    popup.animate([tall(from), tall(to)], { duration: POP_IN, easing: EASE });
  }
  for (const part of popup.children) {
    part.animate([{ opacity: 0, translate: "0 4px", offset: 0 }], { duration: POP_IN, easing: EASE });
  }
}

function popOut(popup: HTMLElement) {
  const copy = still(popup);
  popup.parentNode!.insertBefore(copy, popup);
  const gone = () => copy.remove();
  copy.animate([{ opacity: 1, translate: "0 0" }, AWAY], { duration: POP_OUT, easing: EASE, fill: "forwards" }).onfinish = gone;
  // A window that isn't shown doesn't run animations.
  setTimeout(gone, POP_OUT * 2);
}

function closing(element: HTMLElement) {
  if (element.matches(".popup")) return popOut(element);
  // What marks a place on a map goes the way it came: it only fades, where it was.
  if (element.matches(".marker")) {
    const copy = still(element);
    element.parentNode!.insertBefore(copy, element);
    const gone = () => copy.remove();
    copy.animate([{ opacity: 1 }, { opacity: 0 }], { duration: SLIDE, easing: EASE, fill: "forwards" }).onfinish = gone;
    // A window that isn't shown doesn't run animations.
    setTimeout(gone, SLIDE * 2);
    return;
  }
  const dialog = element.matches("dialog[open]")
    ? element
    : element.querySelector<HTMLElement>("dialog[open]");
  if (dialog) return closeDialog(dialog as HTMLDialogElement);
  const at = places?.get(element);
  const folds = element.matches(PANELS) || element.matches(ROWS);
  if (!folds && !at) return;
  if (at) removed.push(at);
  const move = folds ? frames(element).reverse() : [];
  const copy = still(element);
  element.parentNode!.insertBefore(copy, element);
  // Once the click has been handled, it shows whether another page or tab was opened.
  queueMicrotask(() => {
    if (where() !== before) return at ? leave(copy, at) : copy.remove();
    if (!folds) return copy.remove();
    const gone = () => copy.remove();
    copy.animate(move, { duration: TIME, easing: EASE, fill: "forwards" }).onfinish = gone;
    // A window that isn't shown doesn't run animations.
    setTimeout(gone, SLIDE * 2);
  });
  if (!element.matches(ROWS)) return;
  if (rows.length === 0) {
    queueMicrotask(() => {
      if (rows.length > MOST_ROWS && where() === before) for (const row of rows) row.remove();
      rows = [];
    });
  }
  rows.push(copy);
}

/**
 * What isn't slid in when it shows up: it moves by itself, is drawn again all the time, or is
 * a whole part of the window.
 */
const STILL = ".bar, main, dialog, [popover], option, canvas, .marker, .leaving";

/** Anything else that turns up, such as a button or a line of text, slides in from the side. */
function popsUp(node: Element) {
  if (!document.body.contains(node) || node.closest(".marker, .leaving") || node.matches(STILL)) return false;
  if (node.querySelector("dialog")) return false;
  // Not twice: not what styles.css moves, nor what comes along with something that moves.
  if (getComputedStyle(node).animationName !== "none") return false;
  if (node.getAnimations().some((a) => a.playState === "running")) return false;
  for (let around = node.parentElement; around; around = around.parentElement) {
    if (around.getAnimations().some((a) => a.playState === "running")) return false;
  }
  return true;
}

/** Slides in from a little to the right. What it has of its own stays. */
const slip = (element: Element) =>
  element.animate([{ opacity: 0, translate: "24px 0", offset: 0 }], { duration: TIME, easing: EASE });

/**
 * What only changes what it shows, a word, a picture or a drawing, changes where it is: moving
 * or fading it makes the page blink at every choice. A picture fades in the first time only.
 */
const shown = new WeakSet<Element>();
const fade = (element: Element) =>
  element.animate([{ opacity: 0, offset: 0 }], { duration: TIME, easing: EASE });

function opening(node: Node) {
  if (!(node instanceof HTMLElement || node instanceof SVGSVGElement) || !node.isConnected) return;
  if (!moves()) return;
  if (node instanceof HTMLElement && node.matches(".popup")) {
    popIn(node);
  } else if (node instanceof HTMLElement && node.matches(PANELS) && getComputedStyle(node).animationName === "none") {
    const move = frames(node);
    node.animate(move, { duration: TIME, easing: EASE });
  } else if (node instanceof HTMLElement && node.matches(".marker")) {
    fade(node);
  } else if (popsUp(node)) {
    slip(node);
  }
}

export function startMotion() {
  // A picture shows up when it has loaded, which is often after what it is in.
  window.addEventListener(
    "load",
    ({ target }) => {
      if (!(target instanceof HTMLImageElement) || shown.has(target)) return;
      shown.add(target);
      if (moves() && popsUp(target)) fade(target);
    },
    true,
  );
  /** What is put on the page while a click is handled waits to see what the click did. */
  const put = (node: Node) => {
    // What is put into something that isn't on the page yet comes along with that.
    if (!places || !(node instanceof HTMLElement) || !node.isConnected) return opening(node);
    if (added.push(node) === 1) queueMicrotask(comeIn);
  };
  const note = (event: Event) => {
    before = where();
    turn(event);
    if (wayOf(event.target) && event.type === "click") arrive();
    places = null;
    removed = [];
    measured = undefined;
    if (moves()) {
      places = new WeakMap();
      for (const part of document.querySelectorAll("main, main *")) {
        if (part instanceof HTMLElement) places.set(part, part.getBoundingClientRect());
      }
    }
    // Once the new page is there, what goes after it did close.
    setTimeout(() => {
      before = where();
      places = null;
      removed = [];
      measured = undefined;
    });
  };
  for (const event of ["click", "keydown"]) window.addEventListener(event, note, true);
  // What was chosen in each list before, to tell which way the next choice goes.
  const chosen = new WeakMap<HTMLSelectElement, number>();
  const remember = ({ target }: Event) => {
    if (target instanceof HTMLSelectElement) chosen.set(target, target.selectedIndex);
  };
  for (const event of ["focusin", "pointerdown", "keydown"]) window.addEventListener(event, remember, true);
  // Before React hears of it, so that what it changes is moved like after a click.
  window.addEventListener(
    "input",
    (event) => {
      const list = event.target;
      if (!(list instanceof HTMLSelectElement)) return;
      const was = chosen.get(list);
      if (was === undefined) return;
      chosen.set(list, list.selectedIndex);
      // As it was with the earlier choice.
      const now = list.selectedIndex;
      list.selectedIndex = was;
      note(event);
      fromList = true;
      setTimeout(() => (fromList = false));
      list.selectedIndex = now;
      aim(wayInList(was, now));
    },
    true,
  );
  const { appendChild, insertBefore, removeChild } = Node.prototype;
  Node.prototype.appendChild = function <T extends Node>(node: T) {
    const fresh = !node.isConnected;
    appendChild.call(this, node);
    if (fresh) put(node);
    return node;
  };
  Node.prototype.insertBefore = function <T extends Node>(node: T, next: Node | null) {
    // React also moves what is already there, which isn't opening.
    const fresh = !node.isConnected;
    insertBefore.call(this, node, next);
    if (fresh && !(node instanceof Element && node.classList.contains("leaving"))) put(node);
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
