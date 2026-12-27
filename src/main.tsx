import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import "@fontsource-variable/rubik";
import { startMotion } from "./motion";
import "./styles.css";
import { startLook } from "./theme";

startLook();
startMotion();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
