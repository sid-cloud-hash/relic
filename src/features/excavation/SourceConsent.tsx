import { useMemo, useState, type JSX } from "react";
import { tauriApi } from "@/app/tauri";
import {
  COMMON_EXCLUSIONS,
  MAX_EXCLUSIONS,
  parseExclusions,
  validateExclusions
} from "@/lib/exclusions";

export function SourceConsent({
  onConfirm,
  defaultExclusions = []
}: {
  onConfirm: (sourceToken: string, exclusions: string[]) => void;
  defaultExclusions?: string[];
}): JSX.Element {
  const [selecting, setSelecting] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [exclusionText, setExclusionText] = useState(() => defaultExclusions.join("\n"));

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
    } catch {
      setNotice("The folder picker couldn’t be opened.");
    } finally {
      setSelecting(false);
    }
  };

  return (
    <section className="consent" aria-labelledby="consent-title">
      <p className="eyebrow">Source consent</p>
      <h1 id="consent-title">Examine a folder on this device.</h1>
      <p className="consent-lede">
        Source code remains on this device. RE.LIC reads the folder locally and never runs your
        code, package scripts, Git hooks, or network requests.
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
            <li>Writes one artifact to local SQLite</li>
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
          onChange={(event) => setExclusionText(event.target.value)}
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
          <code>node_modules</code> or <code>dist</code>. Up to {MAX_EXCLUSIONS} entries. They are
          used for this scan only unless saved as defaults in Settings.
        </p>
        <p id="exclusion-chips-label" className="quiet-note">
          Common exclusions
        </p>
        <div className="exclusion-chips" role="group" aria-labelledby="exclusion-chips-label">
          {COMMON_EXCLUSIONS.map((value) => (
            <button
              type="button"
              key={value}
              className="chip"
              aria-pressed={entries.includes(value)}
              onClick={() => toggleExclusion(value)}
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
          onClick={chooseFolder}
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
