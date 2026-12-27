/** How long closing takes, the same as `.leaving` in styles.css. */
const TIME = 180;

/**
 * React takes a window or message away at once. This leaves a copy of it for a moment, which
 * can't be used, so that it is seen to close. Call it while the element is still on the page.
 */
export function leave(element: HTMLElement) {
  if (!window.matchMedia?.("(prefers-reduced-motion: no-preference)").matches) return;
  // Some windows get their size from the element around them.
  const around = element.parentElement?.className ?? "";
  const scrolled = element.scrollTop;
  queueMicrotask(() => {
    // React also calls this while developing, without taking the element away.
    if (element.isConnected) return;
    const copy = element.cloneNode(true) as HTMLElement;
    for (const part of [copy, ...copy.querySelectorAll("[id], [name], [role]")]) {
      for (const name of ["id", "name", "role", "open"]) part.removeAttribute(name);
    }
    copy.classList.add("leaving");
    copy.popover = "manual";
    const holder = document.createElement("div");
    holder.className = around;
    holder.inert = true;
    holder.ariaHidden = "true";
    holder.append(copy);
    document.body.append(holder);
    copy.showPopover();
    copy.scrollTop = scrolled;
    setTimeout(() => holder.remove(), TIME);
  });
}

/** For the `ref` of an element that React takes away. */
export function leaving(element: HTMLElement | null) {
  if (!element) return;
  return () => leave(element);
}
