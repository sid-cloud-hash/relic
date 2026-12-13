import { useMemo, useState, type JSX } from "react";
import { tauriApi } from "../../app/tauri";
import {
  COMMON_EXCLUSIONS,
  MAX_EXCLUSIONS,
  parseExclusions,
  validateExclusions
} from "../../lib/exclusions";
import type { Callback } from "../../lib/callback";

function errorCode(error: unknown): string | null {
  return typeof error === "object" && error !== null && "code" in error
    ? String((error as { code?: unknown }).code)
    : null;
}

export function SourceConsent({
  onConfirm,
  defaultExclusions = [],
  exclusionText: controlledText,
  onExclusionTextChange
}: {
  onConfirm: Callback<[sourceToken: string, exclusions: string[]]>;
  defaultExclusions?: string[];
  /** Lets the app keep the typed skip list, so a dropped folder uses it too. */
  exclusionText?: string;
  onExclusionTextChange?: Callback<[text: string]>;
}): JSX.Element {
  const [selecting, setSelecting] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [localText, setLocalText] = useState(() => defaultExclusions.join("\n"));
  const exclusionText = controlledText ?? localText;
  const setExclusionText = onExclusionTextChange ?? setLocalText;

  const entries = useMemo(() => parseExclusions(exclusionText), [exclusionText]);
  const validationError = validateExclusions(entries);
  const canSelect = !selecting && validationError === null;

  const toggleExclusion = (value: string) => {
    const next = entries.includes(value)
      ? entries.filter((entry) => entry !== value)
      : [...entries, value];
    setExclusionText(next.join("\n"));
  };

  const chooseFolder = async () => {
    setNotice(null);
    if (validationError !== null) {
      return;
    }
    setSelecting(true);
    try {
      const sourceToken = await tauriApi.selectSourceDirectory();
      if (sourceToken) {
        onConfirm(sourceToken, entries);
      }
    } catch (error) {
      setNotice(
        errorCode(error) === "UnsupportedSource"
          ? "That folder can’t be scanned. Choose another one."
          : "The folder picker couldn’t be opened."
      );
    } finally {
      setSelecting(false);
    }
  };

  return (
    <section className="consent" aria-labelledby="consent-title">
      <p className="eyebrow">New scan</p>
      <h1 id="consent-title">Choose a project folder to check.</h1>
      <p className="consent-lede">
        Your code stays on this PC. RE.LIC only reads the folder: it never runs your code, package
        scripts or Git hooks, and makes no network requests.
      </p>

      <div className="consent-columns">
        <div>
          <h2>Scan limits</h2>
          <ul className="plain-list">
            <li>Up to 5,000 files</li>
            <li>1 MiB per file</li>
            <li>64 KiB text inspected per file</li>
            <li>64 MiB total</li>
            <li>Depth 32</li>
          </ul>
        </div>
        <div>
          <h2>What the scan does</h2>
          <ul className="plain-list">
            <li>Reads file names, sizes, and bounded text</li>
            <li>Records redacted evidence locally</li>
            <li>Saves one report on this PC</li>
            <li>Uploads nothing</li>
          </ul>
        </div>
      </div>

      <div className="consent-exclusions">
        <label htmlFor="scan-exclusions">Skip folders or files (optional)</label>
        <textarea
          id="scan-exclusions"
          name="scan-exclusions"
          rows={3}
          value={exclusionText}
          onChange={(event) => { setExclusionText(event.target.value); }}
          aria-describedby={
            validationError
              ? "scan-exclusions-hint scan-exclusions-error"
              : "scan-exclusions-hint"
          }
          aria-invalid={validationError ? true : undefined}
          spellCheck={false}
          disabled={selecting}
        />
        <p id="scan-exclusions-hint" className="quiet-note">
          Paths relative to the selected folder, one per line or comma separated, such as{" "}
          <code>public/images</code> or <code>examples</code>. Up to {MAX_EXCLUSIONS} entries. They
          are used for this scan only unless saved as defaults in Settings.
        </p>
        <p className="quiet-note">
          Dependency and build folders (node_modules, .git, dist, build, .venv and similar) are
          always skipped.
        </p>
        <p id="exclusion-chips-label" className="quiet-note">
          Other folders people often skip
        </p>
        <div className="exclusion-chips" role="group" aria-labelledby="exclusion-chips-label">
          {COMMON_EXCLUSIONS.map((value) => (
            <button
              type="button"
              key={value}
              className="chip"
              aria-pressed={entries.includes(value)}
              onClick={() => { toggleExclusion(value); }}
              disabled={selecting}
            >
              {value}
            </button>
          ))}
        </div>
        {validationError ? (
          <p id="scan-exclusions-error" className="consent-error" role="alert">
            {validationError}
          </p>
        ) : null}
      </div>

      <div className="consent-action">
        <button
          type="button"
          className="button button-primary"
          onClick={() => {
            // chooseFolder reports its own failures through the notice.
            void chooseFolder();
          }}
          disabled={!canSelect}
        >
          {selecting ? "Opening folder picker…" : "Select folder"}
        </button>
        <p className="quiet-note">
          The folder stays in memory for this session so a failed scan can be retried. Only its
          name is saved with the report; the full path and its contents never leave this device.
        </p>
      </div>

      {notice ? (
        <p className="quiet-notice" role="status">
          {notice}
        </p>
      ) : null}
    </section>
  );
}
