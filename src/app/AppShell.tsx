import type { PropsWithChildren } from "react";
import { Breadcrumbs, type Crumb } from "@/components/Breadcrumbs";
import { DemoBadge } from "@/components/DemoBadge";
import { ErrorBoundary } from "@/components/ErrorBoundary";

export type { Crumb };

export function AppShell({
  children,
  demo = false,
  crumbs,
  onHome,
  onSettings
}: PropsWithChildren<{
  demo?: boolean;
  crumbs: Crumb[];
  onHome: () => void;
  onSettings?: () => void;
}>) {
  return (
    <div className="app-shell">
      <a
        className="skip-link"
        href="#main"
        onClick={(event) => {
          event.preventDefault();
          window.history.replaceState(null, "", "#main");
          document.getElementById("main")?.focus({ preventScroll: true });
        }}
      >
        Skip to content
      </a>
      <header className="app-header">
        <button type="button" className="product-name" onClick={onHome}>
          RE.LIC
        </button>
        <Breadcrumbs crumbs={crumbs} />
        <div className="app-header-tools">
          {demo ? <DemoBadge /> : null}
          {onSettings ? (
            <button type="button" className="button button-quiet" onClick={onSettings}>
              Settings
            </button>
          ) : null}
          <p className="product-posture">Local-first archaeology</p>
        </div>
      </header>
      <main className="app-main" id="main" tabIndex={-1}>
        <ErrorBoundary>{children}</ErrorBoundary>
      </main>
    </div>
  );
}
