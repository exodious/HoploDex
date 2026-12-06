import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
// Bundled with the app (never fetched), so the UI renders offline and no
// request ever leaves the device (constitution Principle V, 001 SC-008).
import "@fontsource-variable/big-shoulders-display";
import "@fontsource-variable/atkinson-hyperlegible-next";
import "@fontsource-variable/atkinson-hyperlegible-mono";
import App from "./App";
import { installBrowserControls } from "./features/app/browserControls";
import { applyTheme, loadTheme } from "./features/app/theme";
import { installZoomKeys, installZoomWheel } from "./features/app/zoomKeys";
import "./styles/global.css";

// The browser's own reload, navigation and menus, off in production builds
// (008 FR-010, FR-012, FR-014). Before React, so its capture listeners run first.
installBrowserControls();
// The in-app zoom's keys, in every build (033 FR-002, research.md §4).
installZoomKeys();
installZoomWheel();

// Before first render, so a chosen theme never flashes the other one.
applyTheme(loadTheme());

createRoot(document.getElementById("root") as HTMLElement).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
