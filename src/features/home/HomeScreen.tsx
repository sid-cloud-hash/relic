import {
  useDeferredValue,
  useEffect,
  useMemo,
  useRef,
  useState,
  type JSX
} from "react";
import type { ArtifactSummaryDto } from "../../app/model";
import { StatusBadge } from "../../components/StatusBadge";
import { formatCount, formatDate } from "../../lib/format";
import type { Callback } from "../../lib/callback";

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
  onOpenArtifact: Callback<[artifact: ArtifactSummaryDto]>;
  onRescanArtifact?: Callback<[artifact: ArtifactSummaryDto]>;
  onDeleteArtifact: Callback<[artifact: ArtifactSummaryDto]>;
}): JSX.Element {
  const [pendingDeleteId, setPendingDeleteId] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const deferredQuery = useDeferredValue(query);
  const [sort, setSort] = useState<SortMode>("newest");
  const cancelRef = useRef<HTMLButtonElement | null>(null);
  const deleteTriggers = useRef<Map<string, HTMLButtonElement>>(new Map());
  const openButtons = useRef<Map<string, HTMLButtonElement>>(new Map());
  const vaultHeading = useRef<HTMLHeadingElement | null>(null);
  const previousDelete = useRef<string | null>(null);
  // Set when a delete is confirmed; once that row leaves the list, focus moves
  // to the row now in its place (or the heading) instead of the lost button.
  const deletedRow = useRef<{ id: string; index: number } | null>(null);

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

  useEffect(() => {
    const deleted = deletedRow.current;
    if (!deleted || visible.some((artifact) => artifact.id === deleted.id)) {
      return;
    }
    deletedRow.current = null;
    // Undefined when the deleted row was the last one left.
    const next = visible[Math.min(deleted.index, visible.length - 1)] as
      | ArtifactSummaryDto
      | undefined;
    const target = (next && openButtons.current.get(next.id)) || vaultHeading.current;
    target?.focus();
  }, [visible]);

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
        <p className="eyebrow">Local code health check</p>
        <h1 id="home-title">Check the health of an app you built fast.</h1>
        <p className="home-lede">
          RE.LIC reads a project folder on this PC and reports leaked keys, risky code, missing
          tests, dependencies and technical debt. It never runs or uploads your code.
        </p>
        <div className="home-actions">
          <button type="button" className="button button-primary" onClick={onExcavate}>
            Scan a folder
          </button>
          <button type="button" className="button" onClick={onOpenDemo}>
            View a sample report
          </button>
        </div>
        <p className="home-demo-note">
          The sample report uses built-in example data and never reads a folder.
        </p>
        <p className="drop-hint">
          Or drag one folder anywhere onto this window to scan it.
        </p>
      </section>

      <section className="vault" aria-labelledby="vault-title" aria-busy={loading}>
        <div className="vault-head">
          <h2 id="vault-title" ref={vaultHeading} tabIndex={-1}>
            Saved reports
          </h2>
          {stats ? (
            <dl className="vault-stats">
              <div>
                <dt>Reports</dt>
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
          <p className="quiet-note" role="status" aria-label="Loading saved reports">
            {noArtifacts ? "Loading saved reports…" : "Refreshing saved reports…"}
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
              <span>Search reports</span>
              <input
                type="search"
                value={query}
                placeholder="Filter by project name"
                onChange={(event) => { setQuery(event.target.value); }}
              />
            </label>
            <label className="vault-field">
              <span>Sort reports</span>
              <select
                value={sort}
                onChange={(event) => {
                  setSort(event.target.value as SortMode);
                }}
              >
                <option value="newest">Newest first</option>
                <option value="name">Project name</option>
                <option value="status">Status</option>
              </select>
            </label>
          </div>
        ) : null}

        {visible.length > 0 ? (
          <ul className="vault-list">
            {visible.map((artifact, index) => (
              <li key={artifact.id} className="vault-row">
                <button
                  type="button"
                  className="vault-item"
                  ref={(node) => {
                    if (node) {
                      openButtons.current.set(artifact.id, node);
                    } else {
                      openButtons.current.delete(artifact.id);
                    }
                  }}
                  onClick={() => { onOpenArtifact(artifact); }}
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
                      Delete this report?
                    </p>
                    <p id={`delete-desc-${artifact.id}`} className="quiet-note">
                      This removes the saved report from this PC. The scanned folder is not touched.
                    </p>
                    <span className="vault-delete-actions">
                      <button
                        type="button"
                        className="button button-danger"
                        onClick={() => {
                          deletedRow.current = { id: artifact.id, index };
                          setPendingDeleteId(null);
                          onDeleteArtifact(artifact);
                        }}
                      >
                        Delete report
                      </button>
                      <button
                        type="button"
                        className="button button-quiet"
                        ref={cancelRef}
                        onClick={() => { setPendingDeleteId(null); }}
                      >
                        Cancel
                      </button>
                    </span>
                  </div>
                ) : (
                  <span className="vault-actions">
                    {onRescanArtifact ? (
                      <button
                        type="button"
                        className="button button-quiet"
                        aria-label={`Rescan ${artifact.sourceName}`}
                        onClick={() => { onRescanArtifact(artifact); }}
                      >
                        Rescan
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
                      onClick={() => { setPendingDeleteId(artifact.id); }}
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
            <p className="quiet-note">No reports yet. Scan a folder to get your first one.</p>
            <button type="button" className="button" onClick={onExcavate}>
              Scan a folder
            </button>
          </div>
        ) : null}

        {!loading && !noArtifacts && visible.length === 0 ? (
          <p className="quiet-note">
            No reports match “{deferredQuery.trim()}”.
          </p>
        ) : null}
      </section>
    </div>
  );
}
