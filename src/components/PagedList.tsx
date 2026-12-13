import { useState, type JSX, type ReactNode } from "react";
import { FINDING_PAGE_SIZE } from "../features/artifact/reportModel";
import type { Callback } from "../lib/callback";

/** Renders the first page of a long list with a "Show more" button for the rest. */
export function PagedList<T>({
  items,
  renderItem,
  noun,
  className,
  ordered = false
}: {
  items: T[];
  renderItem: Callback<[item: T, index: number], ReactNode>;
  noun: string;
  className?: string;
  ordered?: boolean;
}): JSX.Element {
  const [limit, setLimit] = useState(FINDING_PAGE_SIZE);
  const List = ordered ? "ol" : "ul";
  return (
    <>
      <List className={className}>{items.slice(0, limit).map(renderItem)}</List>
      {items.length > limit ? (
        <button
          type="button"
          className="button button-quiet"
          onClick={() => { setLimit((current) => current + FINDING_PAGE_SIZE); }}
        >
          Show more {noun} ({items.length - limit} remaining)
        </button>
      ) : null}
    </>
  );
}
