import { useEffect, useState } from "react";
import type { PreferencesDto } from "./model";
import { tauriApi } from "./tauri";

export const THEME_CACHE_KEY = "relic-theme";

// Saved preferences, applied to the document as they change.
export function usePreferences() {
  const [preferences, setPreferences] = useState<PreferencesDto>({
    defaultExclusions: [],
    reduceMotion: false,
    theme: "system"
  });
  const [preferenceState, setPreferenceState] = useState<"loading" | "ready" | "saving">(
    "loading"
  );
  const [preferenceError, setPreferenceError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    tauriApi
      .getPreferences()
      .then((loaded) => {
        if (active) {
          setPreferences(loaded);
          setPreferenceState("ready");
        }
      })
      .catch(() => {
        // Defaults keep the app usable when the local store cannot answer.
        if (active) {
          setPreferenceState("ready");
        }
      });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    document.documentElement.dataset.reducedMotion = preferences.reduceMotion
      ? "true"
      : "false";
    document.documentElement.dataset.theme = preferences.theme;
    if (preferenceState !== "loading") {
      try {
        window.localStorage.setItem(THEME_CACHE_KEY, preferences.theme);
      } catch {
        // The cache only avoids a flash on start-up.
      }
    }
  }, [preferences.reduceMotion, preferences.theme, preferenceState]);

  const savePreferences = (next: PreferencesDto) => {
    setPreferenceState("saving");
    setPreferenceError(null);
    tauriApi
      .savePreferences(next)
      .then(() => {
        setPreferences(next);
        setPreferenceState("ready");
      })
      .catch(() => {
        setPreferenceError("Preferences couldn’t be saved.");
        setPreferenceState("ready");
      });
  };

  return { preferences, preferenceState, preferenceError, setPreferenceError, savePreferences };
}
