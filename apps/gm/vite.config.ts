import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  build: { target: "es2022" },
  server: {
    proxy: {
      // vtt-dev (cargo run -p vtt-dev -- examples/yarrow-hollow)
      "/api": "http://localhost:3100",
      "/vault": "http://localhost:3100",
    },
  },
});
