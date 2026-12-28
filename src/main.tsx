import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { Broken } from "./Broken";
import { startTelling } from "./downloads/tell";
import { noteError } from "./noteError";
import "@fontsource-variable/rubik";
import { startMotion } from "./motion";
import { startMouseBack } from "./mouseBack";
import "./styles.css";
import { startLook } from "./theme";

startLook();
startMotion();
startMouseBack();
startTelling();
window.addEventListener("error", (event) => noteError(event.error ?? event.message));
window.addEventListener("unhandledrejection", (event) => noteError(event.reason));

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Broken onReload={() => location.reload()}>
      <App />
    </Broken>
  </StrictMode>,
);
