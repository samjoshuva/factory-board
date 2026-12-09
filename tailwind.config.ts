import type { Config } from "tailwindcss";
import preset from "./design-tokens/tailwind-preset";

export default {
  presets: [preset],
  darkMode: "class",
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
} satisfies Config;
