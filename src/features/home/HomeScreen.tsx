import {
  useDeferredValue,
  useEffect,
  useMemo,
  useRef,
  useState,
  type JSX
} from "react";
import type { ArtifactSummaryDto } from "@/app/model";
import { StatusBadge } from "@/components/StatusBadge";
import { formatCount, formatDate } from "@/lib/format";

type SortMode = "newest" | "name" | "status";

const STATUS_ORDER: Record<ArtifactSummaryDto["status"], number> = {
  partial: 0,
  complete: 1,
  empty: 2
};

function findingLabel(count: number): string {
  return count === 1 ? "1 finding" : `${formatCount(count)} findings`;
}

export function HomeScreen({
  artifacts,
  loading,
  error,
  onRetry,
  onExcavate,
  onOpenDemo,
  onOpenArtifact,
  onRescanArtifact,
  onDeleteArtifact
}: {
  artifacts: ArtifactSummaryDto[];
  loading: boolean;
  error: string | null;
  onRetry: () => void;
  onExcavate: () => void;
  onOpenDemo: () => void;
  onOpenArtifact: (artifact: ArtifactSummaryDto) => void;
  onRescanArtifact?: (artifact: ArtifactSummaryDto) => void;
  onDeleteArtifact: (artifact: ArtifactSummaryDto) => void;
}): JSX.Element {
  const [pendingDeleteId, setPendingDeleteId] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const deferredQuery = useDeferredValue(query);
  const [sort, setSort] = useState<SortMode>("newest");
  const cancelRef = useRef<HTMLButtonElement | null>(null);
  const deleteTriggers = useRef(new Map<string, HTMLButtonElement>());
  const previousDelete = useRef<string | null>(null);

  useEffect(() => {
    if (pendingDeleteId) {
      previousDelete.current = pendingDeleteId;
      cancelRef.current?.focus();
      return;
    }
    const previous = previousDelete.current;
    previousDelete.current = null;
    if (previous) {
      deleteTriggers.current.get(previous)?.focus();
    }
  }, [pendingDeleteId]);

  const visible = useMemo(() => {
    const needle = deferredQuery.trim().toLowerCase();
    const filtered =
      needle.length === 0
        ? artifacts
        : artifacts.filter((artifact) => artifact.sourceName.toLowerCase().includes(needle));
    return [...filtered].sort((left, right) => {
      if (sort === "name") {
        return left.sourceName.localeCompare(right.sourceName);
      }
      if (sort === "status") {
        return (
          STATUS_ORDER[left.status] - STATUS_ORDER[right.status] ||
          right.scannedAt.localeCompare(left.scannedAt)
        );
      }
      return right.scannedAt.localeCompare(left.scannedAt);
    });
  }, [artifacts, deferredQuery, sort]);

  const stats = useMemo(() => {
    if (artifacts.length === 0) {
      return null;
    }
    const latest = artifacts.reduce(
      (current, artifact) => (artifact.scannedAt > current ? artifact.scannedAt : current),
      artifacts[0].scannedAt
    );
    return {
      total: artifacts.length,
      latest,
      partial: artifacts.filter((artifact) => artifact.status === "partial").length
    };
  }, [artifacts]);

  const noArtifacts = artifacts.length === 0;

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
        <p className="drop-hint">
          Drag a folder anywhere on this window to scan it. The path stays inside the app
          process; only an opaque token reaches the interface.
        </p>
      </section>

      <section className="vault" aria-labelledby="vault-title" aria-busy={loading}>
        <div className="vault-head">
          <h2 id="vault-title">Local artifacts</h2>
          {stats ? (
            <dl className="vault-stats">
              <div>
                <dt>Artifacts</dt>
                <dd>{formatCount(stats.total)}</dd>
              </div>
              <div>
                <dt>Latest</dt>
                <dd>{formatDate(stats.latest)}</dd>
              </div>
              {stats.partial > 0 ? (
                <div>
                  <dt>Partial scans</dt>
                  <dd>{formatCount(stats.partial)}</dd>
                </div>
              ) : null}
            </dl>
          ) : null}
        </div>

        {error ? (
          <div className="vault-error" role="alert">
            <p>{error}</p>
            <button type="button" className="button button-quiet" onClick={onRetry}>
              Retry
            </button>
          </div>
        ) : null}

        {loading ? (
          <p className="quiet-note" role="status" aria-label="Loading artifacts">
            {noArtifacts ? "Loading artifacts…" : "Refreshing artifacts…"}
          </p>
        ) : null}

        {loading && noArtifacts ? (
          <ul className="vault-list vault-skeleton" aria-hidden="true">
            {[0, 1, 2].map((row) => (
              <li key={row} className="vault-row">
                <span className="skeleton-bar" />
              </li>
            ))}
          </ul>
        ) : null}

        {!noArtifacts ? (
          <div className="vault-toolbar">
            <label className="vault-field">
              <span>Search artifacts</span>
              <input
                type="search"
                value={query}
                placeholder="Filter by source name"
                onChange={(event) => setQuery(event.target.value)}
              />
            </label>
            <label className="vault-field">
              <span>Sort artifacts</span>
              <select value={sort} onChange={(event) => setSort(event.target.value as SortMode)}>
                <option value="newest">Newest first</option>
                <option value="name">Source name</option>
                <option value="status">Status</option>
              </select>
            </label>
          </div>
        ) : null}

        {visible.length > 0 ? (
          <ul className="vault-list">
            {visible.map((artifact) => (
              <li key={artifact.id} className="vault-row">
                <button
                  type="button"
                  className="vault-item"
                  onClick={() => onOpenArtifact(artifact)}
                >
                  <span className="vault-name">{artifact.sourceName}</span>
                  <span className="vault-meta">
                    <time dateTime={artifact.scannedAt} title={artifact.scannedAt}>
                      {formatDate(artifact.scannedAt)}
                    </time>
                    <StatusBadge status={artifact.status} />
                    <span>{findingLabel(artifact.findingCount)}</span>
                    {artifact.highSeverityCount > 0 ? (
                      <span className="vault-high">
                        {formatCount(artifact.highSeverityCount)} high impact
                      </span>
                    ) : null}
                    {artifact.hasPreviousScan ? (
                      <span className="vault-history">Previous scan available</span>
                    ) : null}
                  </span>
                </button>
                {pendingDeleteId === artifact.id ? (
                  <div
                    className="vault-delete-panel"
                    role="alertdialog"
                    aria-labelledby={`delete-title-${artifact.id}`}
                    aria-describedby={`delete-desc-${artifact.id}`}
                  >
                    <p id={`delete-title-${artifact.id}`} className="vault-delete-title">
                      Delete this artifact?
                    </p>
                    <p id={`delete-desc-${artifact.id}`} className="quiet-note">
                      This removes the saved scan from this device. The scanned folder is not touched.
                    </p>
                    <span className="vault-delete-actions">
                      <button
                        type="button"
                        className="button button-danger"
                        onClick={() => {
                          setPendingDeleteId(null);
                          onDeleteArtifact(artifact);
                        }}
                      >
                        Delete artifact
                      </button>
                      <button
                        type="button"
                        className="button button-quiet"
                        ref={cancelRef}
                        onClick={() => setPendingDeleteId(null)}
                      >
                        Cancel
                      </button>
                    </span>
                  </div>
                ) : (
                  <span className="vault-actions">
                    {artifact.hasPreviousScan ? (
                      <button
                        type="button"
                        className="button button-quiet"
                        aria-label={`Rescan and compare ${artifact.sourceName}`}
                        onClick={() => onRescanArtifact?.(artifact)}
                      >
                        Rescan &amp; compare
                      </button>
                    ) : null}
                    <button
                      type="button"
                      className="button button-quiet"
                      aria-label={`Delete ${artifact.sourceName}`}
                      ref={(node) => {
                        if (node) {
                          deleteTriggers.current.set(artifact.id, node);
                        } else {
                          deleteTriggers.current.delete(artifact.id);
                        }
                      }}
                      onClick={() => setPendingDeleteId(artifact.id)}
                    >
                      Delete
                    </button>
                  </span>
                )}
              </li>
            ))}
          </ul>
        ) : null}

        {!loading && noArtifacts && !error ? (
          <div className="vault-empty">
            <p className="quiet-note">No specimens yet. Excavate a folder to begin.</p>
            <button type="button" className="button" onClick={onExcavate}>
              Scan your first folder
            </button>
          </div>
        ) : null}

        {!loading && !noArtifacts && visible.length === 0 ? (
          <p className="quiet-note">
            No artifacts match “{deferredQuery.trim()}”.
          </p>
        ) : null}
      </section>
    </div>
  );
}
