import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import "./styles.css";
import { initUiScale } from "./lib/ui-scale";
import { loadSettings } from "./lib/settings";

initUiScale(loadSettings().fontSize);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
