import { useDeferredValue, useState, type JSX } from "react";
import type { DependencyDto } from "../../app/model";
import { DEPENDENCY_PAGE_SIZE } from "./reportModel";

function dependencyLocation(dependency: DependencyDto): string {
  return dependency.lineStart === null
    ? dependency.manifestPath
    : `${dependency.manifestPath}:${dependency.lineStart}`;
}

export function DependencyInventory({
  dependencies
}: {
  dependencies: DependencyDto[];
}): JSX.Element {
  const [query, setQuery] = useState("");
  const deferredQuery = useDeferredValue(query);
  const [directOnly, setDirectOnly] = useState(false);
  const [limit, setLimit] = useState(DEPENDENCY_PAGE_SIZE);

  if (dependencies.length === 0) {
    return (
      <p className="quiet-note">
        No dependency manifest or supported lockfile was found, so no dependency inventory was
        produced.
      </p>
    );
  }

  const direct = dependencies.filter((dependency) => dependency.direct).length;
  const indirect = dependencies.length - direct;
  const needle = deferredQuery.trim().toLowerCase();
  const filtered = dependencies.filter((dependency) => {
    if (directOnly && !dependency.direct) {
      return false;
    }
    if (!needle) {
      return true;
    }
    return [dependency.name, dependency.ecosystem, dependency.manifestPath].some((value) =>
      value.toLowerCase().includes(needle)
    );
  });
  const visible = filtered.slice(0, limit);
  const filtering = needle.length > 0 || directOnly;

  return (
    <details className="dependency-details">
      <summary>
        {dependencies.length} declared {dependencies.length === 1 ? "dependency" : "dependencies"}{" "}
        ({direct} direct, {indirect} indirect)
      </summary>
      <div className="dependency-controls">
        <label className="vault-field">
          <span>Filter dependencies</span>
          <input
            type="search"
            value={query}
            placeholder="Filter by name, ecosystem, or manifest"
            onChange={(event) => {
              setQuery(event.target.value);
              setLimit(DEPENDENCY_PAGE_SIZE);
            }}
          />
        </label>
        <label className="checkbox-control">
          <input
            type="checkbox"
            checked={directOnly}
            onChange={(event) => {
              setDirectOnly(event.target.checked);
              setLimit(DEPENDENCY_PAGE_SIZE);
            }}
          />
          <span>Direct dependencies only</span>
        </label>
      </div>
      {filtering ? (
        <p className="quiet-note">
          Showing {filtered.length} of {dependencies.length} declared dependencies
        </p>
      ) : null}
      <table className="dependency-table">
        <caption className="sr-only">Declared dependencies</caption>
        <thead>
          <tr>
            <th scope="col">Name</th>
            <th scope="col">Ecosystem</th>
            <th scope="col">Scope</th>
            <th scope="col">Declared</th>
            <th scope="col">Resolved</th>
            <th scope="col">Relationship</th>
            <th scope="col">Location</th>
          </tr>
        </thead>
        <tbody>
          {visible.map((dependency) => (
            <tr key={dependency.id}>
              <td>{dependency.name}</td>
              <td>{dependency.ecosystem}</td>
              <td>{dependency.scope}</td>
              <td>{dependency.versionReq}</td>
              <td>{dependency.resolvedVersion ?? "—"}</td>
              <td>{dependency.direct ? "Direct" : "Indirect"}</td>
              <td>{dependencyLocation(dependency)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {filtered.length === 0 ? (
        <p className="quiet-note">No dependencies match the current filter.</p>
      ) : null}
      {filtered.length > limit ? (
        <button
          type="button"
          className="button button-quiet"
          onClick={() => { setLimit((current) => current + DEPENDENCY_PAGE_SIZE); }}
        >
          Show more dependencies ({filtered.length - limit} remaining)
        </button>
      ) : null}
    </details>
  );
}
