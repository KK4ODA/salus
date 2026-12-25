import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  // The window's content policy allows no inline data for scripts or fonts.
  build: { target: "chrome120", assetsInlineLimit: 0, modulePreload: false },
});
