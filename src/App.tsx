import { useEffect, useRef, useState, type JSX } from "react";
import { AppShell } from "./app/AppShell";
import type { ArtifactDto, ArtifactSummaryDto } from "./app/model";
import { tauriApi } from "./app/tauri";
import { DemoBadge } from "./components/DemoBadge";
import { ArtifactReport } from "./features/artifact/ArtifactReport";
import { ExcavationScreen, type ExcavationState } from "./features/excavation/ExcavationScreen";
import { SourceConsent } from "./features/excavation/SourceConsent";
import { OpportunityGraph } from "./features/graph/OpportunityGraph";
import { HomeScreen } from "./features/home/HomeScreen";
import { ResurrectionPlan } from "./features/resurrection/ResurrectionPlan";

export type AppView =
  | { kind: "home" }
  | { kind: "consent" }
  | { kind: "excavating"; rootPath: string }
  | { kind: "artifact"; artifact: ArtifactDto }
  | { kind: "resurrection"; artifact: ArtifactDto; opportunityId: string };

function errorCode(error: unknown): string {
  if (typeof error === "object" && error !== null && "code" in error) {
    const code = (error as { code?: unknown }).code;
    if (typeof code === "string" && code.length > 0) {
      return code;
    }
  }
  return "Unknown";
}

export default function App() {
  const [view, setView] = useState<AppView>({ kind: "home" });
  const [artifacts, setArtifacts] = useState<ArtifactSummaryDto[]>([]);
  const [homeNotice, setHomeNotice] = useState<string | null>(null);
  const [excavation, setExcavation] = useState<ExcavationState>({ kind: "running" });
  const openRequest = useRef(0);
  const scanRequest = useRef(0);

  useEffect(() => {
    let active = true;
    tauriApi
      .listArtifacts()
      .then((items) => {
        if (active) {
          setArtifacts(items);
        }
      })
      .catch(() => {
        if (active) {
          setHomeNotice("The local artifact vault couldn’t be read.");
        }
      });
    return () => {
      active = false;
    };
  }, []);

  const startScan = (rootPath: string) => {
    const request = scanRequest.current + 1;
    scanRequest.current = request;
    openRequest.current += 1;
    setView({ kind: "excavating", rootPath });
    setExcavation({ kind: "running" });
    tauriApi
      .scanSource(rootPath)
      .then((artifact) => {
        if (request !== scanRequest.current) {
          return;
        }
        const summary: ArtifactSummaryDto = {
          id: artifact.id,
          sourceName: artifact.sourceName,
          scannedAt: artifact.scannedAt,
          status: artifact.status
        };
        setArtifacts((current) => [
          summary,
          ...current.filter((item) => item.id !== artifact.id)
        ]);
        setView({ kind: "artifact", artifact });
      })
      .catch((error) => {
        if (request === scanRequest.current) {
          setExcavation({ kind: "error", code: errorCode(error) });
        }
      });
  };

  const cancelExcavation = () => {
    // Advancing the request counter makes a late scan result stale, so a
    // cancelled or replaced scan can never navigate the user.
    scanRequest.current += 1;
    tauriApi.cancelScan().catch(() => undefined);
    setExcavation({ kind: "running" });
    setView({ kind: "consent" });
  };

  const openArtifact = (summary: ArtifactSummaryDto) => {
    const request = openRequest.current + 1;
    openRequest.current = request;
    setHomeNotice(null);
    tauriApi
      .getArtifact(summary.id)
      .then((artifact) => {
        if (request !== openRequest.current) {
          return;
        }
        if (artifact) {
          setView({ kind: "artifact", artifact });
          return;
        }
        setHomeNotice("That artifact is no longer in the local vault.");
        refreshVault();
      })
      .catch(() => {
        if (request === openRequest.current) {
          setHomeNotice("The artifact couldn’t be read from the local vault.");
        }
      });
  };

  const openDemo = () => {
    const request = openRequest.current + 1;
    openRequest.current = request;
    setHomeNotice(null);
    tauriApi
      .loadDemo()
      .then((artifact) => {
        if (request === openRequest.current) {
          setView({ kind: "artifact", artifact });
        }
      })
      .catch(() => {
        if (request === openRequest.current) {
          setHomeNotice("The demo specimen couldn’t be opened.");
        }
      });
  };

  const refreshVault = () => {
    tauriApi
      .listArtifacts()
      .then(setArtifacts)
      .catch(() => setHomeNotice("The local artifact vault couldn’t be read."));
  };

  const goHome = () => {
    openRequest.current += 1;
    setHomeNotice(null);
    setView({ kind: "home" });
    refreshVault();
  };

  const viewKey =
    view.kind === "artifact"
      ? `artifact:${view.artifact.id}`
      : view.kind === "resurrection"
        ? `resurrection:${view.artifact.id}:${view.opportunityId}`
        : view.kind === "excavating"
          ? `excavating:${excavation.kind}`
          : view.kind;

  useEffect(() => {
    document.documentElement.scrollTop = 0;
    document.body.scrollTop = 0;
    const heading = document.querySelector<HTMLElement>(".app-main h1");
    if (heading) {
      heading.tabIndex = -1;
      heading.focus({ preventScroll: true });
    }
  }, [viewKey]);

  let content: JSX.Element;
  switch (view.kind) {
    case "home":
      content = (
        <div className="view-stack">
          {homeNotice ? (
            <p className="quiet-notice" role="status">
              {homeNotice}
            </p>
          ) : null}
          <HomeScreen
            artifacts={artifacts}
            onExcavate={() => {
              openRequest.current += 1;
              setView({ kind: "consent" });
            }}
            onOpenDemo={openDemo}
            onOpenArtifact={openArtifact}
          />
        </div>
      );
      break;
    case "consent":
      content = (
        <div className="view-stack">
          <button type="button" className="button button-quiet" onClick={goHome}>
            Back to vault
          </button>
          <SourceConsent onConfirm={startScan} />
        </div>
      );
      break;
    case "excavating":
      content = (
        <ExcavationScreen
          state={excavation}
          onRetry={() => startScan(view.rootPath)}
          onCancel={cancelExcavation}
        />
      );
      break;
    case "artifact":
      content = (
        <div className="view-stack artifact-view">
          <button type="button" className="button button-quiet" onClick={goHome}>
            Back to vault
          </button>
          <ArtifactReport
            artifact={view.artifact}
            onSelectOpportunity={(opportunityId) =>
              setView({ kind: "resurrection", artifact: view.artifact, opportunityId })
            }
          />
          <section className="graph-section" aria-labelledby="opportunity-graph-title">
            <div className="graph-heading">
              <h2 id="opportunity-graph-title">Opportunity graph</h2>
              {view.artifact.demo ? <DemoBadge /> : null}
            </div>
            <OpportunityGraph
              graph={view.artifact.graph}
              onSelectOpportunity={(opportunityId) =>
                setView({ kind: "resurrection", artifact: view.artifact, opportunityId })
              }
            />
          </section>
        </div>
      );
      break;
    case "resurrection": {
      const plan = view.artifact.resurrections.find(
        (resurrection) => resurrection.opportunityId === view.opportunityId
      );
      content = plan ? (
        <div className="view-stack">
          <button
            type="button"
            className="button button-quiet"
            onClick={() => setView({ kind: "artifact", artifact: view.artifact })}
          >
            Back to report
          </button>
          <ResurrectionPlan
            resurrection={plan}
            demo={view.artifact.demo}
            onBack={() => setView({ kind: "artifact", artifact: view.artifact })}
          />
        </div>
      ) : (
        <section className="placeholder-view" aria-label="Resurrection unavailable">
          <p className="eyebrow">Resurrection</p>
          <h1>Resurrection</h1>
          <p className="quiet-note">This resurrection plan is unavailable.</p>
          <button
            type="button"
            className="button"
            onClick={() => setView({ kind: "artifact", artifact: view.artifact })}
          >
            Back to report
          </button>
        </section>
      );
      break;
    }
  }

  const demo =
    (view.kind === "artifact" || view.kind === "resurrection") && view.artifact.demo;

  return <AppShell demo={demo}>{content}</AppShell>;
}
