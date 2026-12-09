import { useEffect } from "react";
import { usePref } from "@/lib/prefs";

export type ThemeChoice = "light" | "dark" | "system";
export const THEMES = ["light", "dark", "system"] as const;
// Same key the pre-paint script in index.html reads.
export const THEME_KEY = "theme";

const query = () => window.matchMedia("(prefers-color-scheme: dark)");

export function resolveTheme(choice: ThemeChoice): "light" | "dark" {
  return choice === "system" ? (query().matches ? "dark" : "light") : choice;
}

/** The theme choice (light, dark or system), applied to the root class and kept in sync with the OS. */
export function useTheme() {
  const [choice, setChoice] = usePref<ThemeChoice>(THEME_KEY, "system", THEMES);
  useEffect(() => {
    const apply = () => document.documentElement.classList.toggle("dark", resolveTheme(choice) === "dark");
    apply();
    if (choice !== "system") return;
    const q = query();
    q.addEventListener("change", apply);
    return () => q.removeEventListener("change", apply);
  }, [choice]);
  const next = () => setChoice(choice === "light" ? "dark" : choice === "dark" ? "system" : "light");
  return { choice, setChoice, resolved: resolveTheme(choice), next };
}
