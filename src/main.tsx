import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "./App";
import TestWindow from "./pages/TestWindow";
import "./index.css";

// The backend creates the test window with the label "test".
// Every window loads the same bundle and picks its page from the label.
const isTauri = "__TAURI_INTERNALS__" in window;
const label = isTauri ? getCurrentWindow().label : "main";
const isTestWindow = label === "test";

if (isTestWindow) {
  document.documentElement.classList.add("test-window");
}

const container = document.getElementById("root");
if (!container) {
  throw new Error("Root element #root was not found.");
}

createRoot(container).render(<StrictMode>{isTestWindow ? <TestWindow /> : <App />}</StrictMode>);
