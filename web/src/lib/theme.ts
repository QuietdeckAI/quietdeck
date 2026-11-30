import { useSyncExternalStore } from "react";

/**
 * Light or dark, per browser: "dark" (the default), "light", or "system" (follows the device). It's this browser's
 * convenience, so it lives in localStorage, and index.html applies it before the first paint so the page never
 * flashes the other theme.
 */
export type ThemeChoice = "dark" | "light" | "system";

const KEY = "quietdeck.theme";
const listeners = new Set<() => void>();
const media = window.matchMedia("(prefers-color-scheme: light)");

function read(): ThemeChoice {
  try {
    const v = localStorage.getItem(KEY);
    return v === "light" || v === "system" ? v : "dark";
  } catch {
    return "dark";
  }
}

/** The theme the page shows now. */
function resolved(choice: ThemeChoice): "dark" | "light" {
  return choice === "system" ? (media.matches ? "light" : "dark") : choice;
}

function apply() {
  const theme = resolved(read());
  document.documentElement.dataset.theme = theme;
  document.querySelector('meta[name="theme-color"]')?.setAttribute("content", theme === "light" ? "#fbfcfd" : "#090e12");
  document.querySelector('meta[name="color-scheme"]')?.setAttribute("content", theme);
}

media.addEventListener("change", () => {
  apply();
  for (const l of listeners) l();
});

export function setTheme(choice: ThemeChoice) {
  try {
    localStorage.setItem(KEY, choice);
  } catch {
    // Private windows: it still applies for this page.
  }
  apply();
  for (const l of listeners) l();
}

export function useTheme(): ThemeChoice {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    read,
  );
}

apply();
