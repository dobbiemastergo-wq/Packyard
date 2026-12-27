/** The back and forward buttons on the side of a mouse. */
const BACK = 3;
const FORWARD = 4;

/** What the back button clicks: the first way back that shows. */
function goBack() {
  // A dialog is answered first.
  if (document.querySelector("dialog[open]")) return;
  const all = document.querySelectorAll<HTMLButtonElement>("main button.back, main [data-back]");
  const shown = [...all].find(
    (button) => !button.closest("[hidden], [inert]") && (button.checkVisibility?.() ?? true),
  );
  shown?.click();
}

/** Makes the mouse's back button do what the Back button on the page does. */
export function startMouseBack() {
  const press = (event: MouseEvent) => {
    if (event.button !== BACK && event.button !== FORWARD) return;
    // The window would otherwise go through its own history.
    event.preventDefault();
    if (event.type === "mouseup" && event.button === BACK) goBack();
  };
  window.addEventListener("mousedown", press);
  window.addEventListener("mouseup", press);
  return () => {
    window.removeEventListener("mousedown", press);
    window.removeEventListener("mouseup", press);
  };
}
