import type { JSX } from "react";
import type { ArtifactSummaryDto } from "@/app/model";

export function HomeScreen({
  artifacts,
  onExcavate,
  onOpenDemo,
  onOpenArtifact
}: {
  artifacts: ArtifactSummaryDto[];
  onExcavate: () => void;
  onOpenDemo: () => void;
  onOpenArtifact: (artifact: ArtifactSummaryDto) => void;
}): JSX.Element {
  return (
    <div className="home">
      <section className="home-intro" aria-labelledby="home-title">
        <p className="eyebrow">Local artifact vault</p>
        <h1 id="home-title">Recover the product inside old code.</h1>
        <p className="home-lede">
          Examine a folder on this device. Evidence, conclusions, and artifacts stay local.
        </p>
        <div className="home-actions">
          <button type="button" className="button button-primary" onClick={onExcavate}>
            Excavate a folder
          </button>
          <button type="button" className="button" onClick={onOpenDemo}>
            Open demo specimen
          </button>
        </div>
        <p className="home-demo-note">
          The demo specimen is structured sample data and never reads a folder.
        </p>
      </section>

      <section className="vault" aria-labelledby="vault-title">
        <h2 id="vault-title">Local artifacts</h2>
        {artifacts.length === 0 ? (
          <p className="quiet-note">No specimens yet. Excavate a folder to begin.</p>
        ) : (
          <ul className="vault-list">
            {artifacts.map((artifact) => (
              <li key={artifact.id}>
                <button
                  type="button"
                  className="vault-item"
                  onClick={() => onOpenArtifact(artifact)}
                >
                  <span className="vault-name">{artifact.sourceName}</span>
                  <span className="vault-meta">
                    {artifact.scannedAt} · {artifact.status}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}
