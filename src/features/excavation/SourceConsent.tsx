import { useState, type JSX } from "react";
import { tauriApi } from "@/app/tauri";

export function SourceConsent({ onConfirm }: { onConfirm: (path: string) => void }): JSX.Element {
  const [selecting, setSelecting] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  const chooseFolder = async () => {
    setNotice(null);
    setSelecting(true);
    try {
      const path = await tauriApi.selectSourceDirectory();
      if (path) {
        onConfirm(path);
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

      <div className="consent-action">
        <button
          type="button"
          className="button button-primary"
          onClick={chooseFolder}
          disabled={selecting}
        >
          {selecting ? "Opening folder picker…" : "Select folder"}
        </button>
        <p className="quiet-note">The chosen path is used for this scan only. It is not saved.</p>
      </div>

      {notice ? (
        <p className="quiet-notice" role="status">
          {notice}
        </p>
      ) : null}
    </section>
  );
}
