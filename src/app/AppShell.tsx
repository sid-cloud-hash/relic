import type { PropsWithChildren } from "react";
import { DemoBadge } from "@/components/DemoBadge";

export function AppShell({
  children,
  demo = false
}: PropsWithChildren<{ demo?: boolean }>) {
  return (
    <div className="app-shell">
      <header className="app-header">
        <p className="product-name">RE.LIC</p>
        <div className="app-header-tools">
          {demo ? <DemoBadge /> : null}
          <p className="product-posture">Local-first archaeology</p>
        </div>
      </header>
      <main className="app-main">{children}</main>
    </div>
  );
}
