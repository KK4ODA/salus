import "@fontsource/ibm-plex-sans/latin-400.css";
import "@fontsource/ibm-plex-sans/latin-500.css";
import "@fontsource/ibm-plex-sans/latin-600.css";
import "@fontsource/ibm-plex-sans/latin-ext-400.css";
import "@fontsource/ibm-plex-sans/latin-ext-600.css";
import "./style.css";
import { createRoot } from "react-dom/client";
import { App, Net } from "./App";

// The browser's own menu and shortcuts could print or save a screen, or load the
// page again. Text fields and selected text keep the menu for copying.
addEventListener("contextmenu", (e) => {
  const field = (e.target as Element).closest("input, textarea");
  if (!field && !getSelection()?.toString()) e.preventDefault();
});
addEventListener("keydown", (e) => {
  const browser = e.key === "F5" || e.key === "F7" || ((e.ctrlKey || e.metaKey) && /^[prsuo]$/i.test(e.key));
  if (browser) e.preventDefault();
});

createRoot(document.getElementById("root")!).render(
  <Net>
    <App />
  </Net>,
);
