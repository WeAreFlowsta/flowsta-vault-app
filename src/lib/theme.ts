/**
 * The look the person chose: dark (as the Vault has always been), light, or
 * whatever their system is set to. Kept for this install, not per identity,
 * so the unlock screen wears it too. `public/theme.js` applies it before the
 * first paint; this is what Settings reads and writes.
 */
export type ThemeChoice = "dark" | "light" | "system";

export const THEME_KEY = "vault-theme";
export const THEME_CHOICES: ThemeChoice[] = ["dark", "light", "system"];
export const THEME_LABEL: Record<ThemeChoice, string> = {
  dark: "Dark",
  light: "Light",
  system: "Match system",
};

export function asThemeChoice(stored: string | null | undefined): ThemeChoice {
  return stored === "light" || stored === "system" ? stored : "dark";
}

export function readTheme(): ThemeChoice {
  try {
    return asThemeChoice(localStorage.getItem(THEME_KEY));
  } catch {
    return "dark";
  }
}

export function chooseTheme(choice: ThemeChoice): void {
  try {
    localStorage.setItem(THEME_KEY, choice);
  } catch {
    // No storage: the choice lasts until the window closes.
    document.documentElement.dataset.theme = choice === "light" ? "light" : "dark";
  }
  (window as unknown as { __vaultApplyTheme?: () => void }).__vaultApplyTheme?.();
}
