import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App, { THEME_CACHE_KEY } from "./App";
import "./styles/tokens.css";
import "./styles/app.css";

// Apply the last saved theme before the first paint; App confirms it once
// preferences load. Storage can be unavailable, so failures are ignored.
try {
  const cachedTheme = window.localStorage.getItem(THEME_CACHE_KEY);
  if (cachedTheme === "light" || cachedTheme === "dark" || cachedTheme === "system") {
    document.documentElement.dataset.theme = cachedTheme;
  }
} catch {
  // Keep the stylesheet's system default.
}

const root = document.getElementById("root");
if (!root) {
  throw new Error('RE.LIC could not start: index.html has no element with id "root".');
}

createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>
);
