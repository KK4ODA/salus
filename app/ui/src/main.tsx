import "@fontsource/ibm-plex-sans/latin-400.css";
import "@fontsource/ibm-plex-sans/latin-500.css";
import "@fontsource/ibm-plex-sans/latin-600.css";
import "@fontsource/ibm-plex-sans/latin-ext-400.css";
import "@fontsource/ibm-plex-sans/latin-ext-600.css";
import "./style.css";
import { createRoot } from "react-dom/client";
import { App, Net } from "./App";

createRoot(document.getElementById("root")!).render(
  <Net>
    <App />
  </Net>,
);
