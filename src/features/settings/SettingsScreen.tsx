import { useState, type JSX } from "react";
import type { PreferencesDto, ThemePreference } from "../../app/model";
import { MAX_EXCLUSIONS, parseExclusions, validateExclusions } from "../../lib/exclusions";
import type { Callback } from "../../lib/callback";

export function SettingsScreen({
  preferences,
  state,
  error,
  onSave,
  onBack
}: {
  preferences: PreferencesDto;
  state: "loading" | "ready" | "saving";
  error: string | null;
  onSave: Callback<[next: PreferencesDto]>;
  onBack?: () => void;
}): JSX.Element {
  const [exclusionText, setExclusionText] = useState(() =>
    preferences.defaultExclusions.join("\n")
  );
  const [reduceMotion, setReduceMotion] = useState(preferences.reduceMotion);
  const [theme, setTheme] = useState<ThemePreference>(preferences.theme);
  const [submitted, setSubmitted] = useState(false);
  const [confirmLeave, setConfirmLeave] = useState(false);

  const entries = parseExclusions(exclusionText);
  const validationError = validateExclusions(entries);
  const loading = state === "loading";
  const saving = state === "saving";
  const saved = submitted && state === "ready" && error === null;
  const dirty =
    !loading &&
    !saved &&
    (entries.join("\n") !== preferences.defaultExclusions.join("\n") ||
      reduceMotion !== preferences.reduceMotion ||
      theme !== preferences.theme);

  const goBack = () => {
    if (dirty) {
      setConfirmLeave(true);
      return;
    }
    onBack?.();
  };

  return (
    <section className="settings" aria-labelledby="settings-title">
      {onBack ? (
        <button type="button" className="button button-quiet" onClick={goBack}>
          Back to reports
        </button>
      ) : null}
      {confirmLeave ? (
        <div className="alert" role="alertdialog" aria-labelledby="settings-leave-title">
          <p id="settings-leave-title">You have unsaved changes. Leave without saving?</p>
          <div className="alert-actions">
            <button type="button" className="button button-danger" onClick={onBack}>
              Discard changes
            </button>
            <button
              type="button"
              className="button button-quiet"
              autoFocus
              onClick={() => { setConfirmLeave(false); }}
            >
              Keep editing
            </button>
          </div>
        </div>
      ) : null}
      <p className="eyebrow">Preferences</p>
      <h1 id="settings-title">Settings</h1>
      <p className="consent-lede">These preferences stay on this device.</p>

      {loading ? (
        <p className="quiet-note" role="status">
          Loading preferences…
        </p>
      ) : (
        <div className="settings-form">
          <div className="consent-exclusions">
            <label htmlFor="default-exclusions">Default exclusions</label>
            <textarea
              id="default-exclusions"
              name="default-exclusions"
              rows={4}
              value={exclusionText}
              onChange={(event) => {
                setSubmitted(false);
                setExclusionText(event.target.value);
              }}
              aria-describedby={
                validationError
                  ? "default-exclusions-hint default-exclusions-error"
                  : "default-exclusions-hint"
              }
              aria-invalid={validationError ? true : undefined}
              spellCheck={false}
              disabled={saving}
            />
            <p id="default-exclusions-hint" className="quiet-note">
              Added to every new scan. Paths are relative to the selected folder, one per line
              or comma separated. Up to {MAX_EXCLUSIONS} entries.
            </p>
            {validationError ? (
              <p id="default-exclusions-error" className="consent-error" role="alert">
                {validationError}
              </p>
            ) : null}
          </div>

          <label className="checkbox-control">
            <input
              type="checkbox"
              checked={reduceMotion}
              onChange={(event) => {
                setSubmitted(false);
                setReduceMotion(event.target.checked);
              }}
              disabled={saving}
            />
            <span>Reduce motion</span>
          </label>
          <p className="quiet-note">
            Reduces non-essential animation and smooth scrolling across the app.
          </p>

          <fieldset className="theme-control">
            <legend>Theme</legend>
            {(
              [
                ["system", "Follow system"],
                ["light", "Light"],
                ["dark", "Dark"]
              ] as const
            ).map(([value, label]) => (
              <label key={value} className="radio-control">
                <input
                  type="radio"
                  name="theme"
                  value={value}
                  checked={theme === value}
                  onChange={() => {
                    setSubmitted(false);
                    setTheme(value);
                  }}
                  disabled={saving}
                />
                <span>{label}</span>
              </label>
            ))}
          </fieldset>

          <div className="settings-action">
            <button
              type="button"
              className="button button-primary"
              onClick={() => {
                setSubmitted(true);
                onSave({ defaultExclusions: entries, reduceMotion, theme });
              }}
              disabled={saving || validationError !== null}
            >
              {saving ? "Saving preferences…" : "Save preferences"}
            </button>
            {dirty ? <span className="quiet-note">Unsaved changes</span> : null}
          </div>

          {error ? (
            <p className="quiet-notice" role="alert">
              {error}
            </p>
          ) : null}
          {saved ? (
            <p className="quiet-note" role="status" aria-live="polite">
              Preferences saved.
            </p>
          ) : null}
        </div>
      )}
    </section>
  );
}
