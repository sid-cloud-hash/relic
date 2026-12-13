import { useEffect, useRef, useState, type JSX } from "react";
import { AppShell, type Crumb } from "./app/AppShell";
import type {
  ArtifactDiff,
  ArtifactDto,
  ArtifactSummaryDto,
  ExportState,
  PreferencesDto,
  ScanProgressDto
} from "./app/model";
import { tauriApi } from "./app/tauri";
import { DemoBadge } from "./components/DemoBadge";
import { ArtifactReport } from "./features/artifact/ArtifactReport";
import { ExcavationScreen, type ExcavationState } from "./features/excavation/ExcavationScreen";
import { SourceConsent } from "./features/excavation/SourceConsent";
import { OpportunityGraph } from "./features/graph/OpportunityGraph";
import { HomeScreen } from "./features/home/HomeScreen";
import { ResurrectionPlan } from "./features/resurrection/ResurrectionPlan";
import { SettingsScreen } from "./features/settings/SettingsScreen";

export type AppView =
  | { kind: "home" }
  | { kind: "consent" }
  | { kind: "settings" }
  | { kind: "excavating"; sourceToken: string; exclusions: string[] }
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
  const [vaultLoading, setVaultLoading] = useState(true);
  const [vaultError, setVaultError] = useState<string | null>(null);
  const [homeNotice, setHomeNotice] = useState<string | null>(null);
  const [excavation, setExcavation] = useState<ExcavationState>({ kind: "running" });
  const [scanProgress, setScanProgress] = useState<ScanProgressDto | null>(null);
  const [scanRun, setScanRun] = useState(0);
  const [exportState, setExportState] = useState<ExportState>({ kind: "idle" });
  const [preferences, setPreferences] = useState<PreferencesDto>({
    defaultExclusions: [],
    reduceMotion: false,
    theme: "system"
  });
  const [preferenceState, setPreferenceState] = useState<"loading" | "ready" | "saving">(
    "loading"
  );
  const [preferenceError, setPreferenceError] = useState<string | null>(null);
  const [diffResult, setDiffResult] = useState<{
    artifactId: string;
    diff: ArtifactDiff | null;
  } | null>(null);
  const [sourceTokens, setSourceTokens] = useState<Map<string, string>>(() => new Map());
  const openRequest = useRef(0);
  const scanRequest = useRef(0);
  const vaultRequest = useRef(0);
  const exportRequest = useRef(0);

  useEffect(() => {
    const request = vaultRequest.current + 1;
    vaultRequest.current = request;
    let active = true;
    tauriApi
      .listArtifacts()
      .then((items) => {
        if (active && request === vaultRequest.current) {
          setArtifacts(items);
          setVaultError(null);
          setVaultLoading(false);
        }
      })
      .catch(() => {
        if (active && request === vaultRequest.current) {
          setVaultError("The local artifact vault couldn’t be read.");
          setVaultLoading(false);
        }
      });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    let active = true;
    tauriApi
      .getPreferences()
      .then((loaded) => {
        if (active) {
          setPreferences(loaded);
          setPreferenceState("ready");
        }
      })
      .catch(() => {
        // Defaults keep the app usable when the local store cannot answer.
        if (active) {
          setPreferenceState("ready");
        }
      });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    document.documentElement.dataset.reducedMotion = preferences.reduceMotion
      ? "true"
      : "false";
    document.documentElement.dataset.theme = preferences.theme;
  }, [preferences.reduceMotion, preferences.theme]);

  const startScan = (sourceToken: string, exclusions: string[] = []) => {
    const request = scanRequest.current + 1;
    scanRequest.current = request;
    openRequest.current += 1;
    exportRequest.current += 1;
    setExportState({ kind: "idle" });
    setScanRun((current) => current + 1);
    setView({ kind: "excavating", sourceToken, exclusions });
    setExcavation({ kind: "running" });
    setScanProgress(null);
    tauriApi
      .scanSource(sourceToken, exclusions, (progress) => {
        if (request === scanRequest.current) {
          setScanProgress(progress);
        }
      })
      .then((artifact) => {
        if (request !== scanRequest.current) {
          return;
        }
        setSourceTokens((current) => new Map(current).set(artifact.id, sourceToken));
        const summary: ArtifactSummaryDto = {
          id: artifact.id,
          sourceName: artifact.sourceName,
          scannedAt: artifact.scannedAt,
          status: artifact.status,
          findingCount: artifact.findings.length,
          highSeverityCount: artifact.findings.filter(
            (finding) => finding.severity === "high"
          ).length,
          hasPreviousScan: artifact.hasPreviousScan
        };
        // Invalidate any vault list still in flight: its snapshot predates
        // this artifact and must not replace the prepended result.
        vaultRequest.current += 1;
        setArtifacts((current) => [
          summary,
          ...current.filter((item) => item.id !== artifact.id)
        ]);
        setVaultError(null);
        setVaultLoading(false);
        // A scan can finish in the background without changing the selected view.
        setView((current) =>
          current.kind === "excavating" ? { kind: "artifact", artifact } : current
        );
      })
      .catch((error) => {
        if (request === scanRequest.current) {
          setExcavation({ kind: "error", code: errorCode(error) });
        }
      });
  };

  // A dropped folder is staged in Rust. Polling is the only way the renderer
  // learns about it, and it receives an opaque token rather than the path.
  useEffect(() => {
    if (view.kind === "excavating") {
      return;
    }
    let active = true;
    const poll = () => {
      tauriApi
        .takeDroppedSource()
        .then((token) => {
          if (active && token) {
            startScan(token, preferences.defaultExclusions);
          }
        })
        .catch(() => undefined);
    };
    const timer = window.setInterval(poll, 900);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
    // `view.kind` restarts polling when a scan view ends; preferences feed the
    // default exclusions for the dropped scan.
  }, [view.kind, preferences.defaultExclusions]);

  const activeArtifact =
    view.kind === "artifact" || view.kind === "resurrection" ? view.artifact : null;
  const activeArtifactId = activeArtifact?.id ?? null;
  const activeHasPreviousScan = activeArtifact?.hasPreviousScan ?? false;
  const diff =
    activeArtifactId && diffResult?.artifactId === activeArtifactId
      ? diffResult.diff
      : null;
  const diffState: "idle" | "loading" | "ready" =
    !activeArtifactId || !activeHasPreviousScan
      ? "idle"
      : diffResult?.artifactId === activeArtifactId
        ? "ready"
        : "loading";

  useEffect(() => {
    if (!activeArtifactId || !activeHasPreviousScan) {
      return;
    }
    let active = true;
    tauriApi
      .compareArtifact(activeArtifactId)
      .then((result) => {
        if (active) {
          setDiffResult({ artifactId: activeArtifactId, diff: result });
        }
      })
      .catch(() => {
        if (active) {
          setDiffResult({ artifactId: activeArtifactId, diff: null });
        }
      });
    return () => {
      active = false;
    };
  }, [activeArtifactId, activeHasPreviousScan]);

  const cancelExcavation = () => {
    // Advancing the request counter makes a late scan result stale, so a
    // cancelled or replaced scan can never navigate the user.
    scanRequest.current += 1;
    setScanProgress(null);
    tauriApi.cancelScan().catch(() => undefined);
    setExcavation({ kind: "running" });
    setView({ kind: "consent" });
  };

  const openArtifact = (summary: ArtifactSummaryDto) => {
    const request = openRequest.current + 1;
    openRequest.current = request;
    exportRequest.current += 1;
    setExportState({ kind: "idle" });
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
    exportRequest.current += 1;
    setExportState({ kind: "idle" });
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
    const request = vaultRequest.current + 1;
    vaultRequest.current = request;
    setVaultLoading(true);
    setVaultError(null);
    tauriApi
      .listArtifacts()
      .then((items) => {
        if (request === vaultRequest.current) {
          setArtifacts(items);
          setVaultError(null);
          setVaultLoading(false);
        }
      })
      .catch(() => {
        if (request === vaultRequest.current) {
          setVaultError("The local artifact vault couldn’t be read.");
          setVaultLoading(false);
        }
      });
  };

  const rescanArtifact = (summary: ArtifactSummaryDto) => {
    setHomeNotice(null);
    tauriApi
      .selectSourceDirectory()
      .then((token) => {
        if (token) {
          startScan(token, preferences.defaultExclusions);
        } else {
          setHomeNotice(`Rescan of ${summary.sourceName} was cancelled.`);
        }
      })
      .catch(() => {
        setHomeNotice("The folder picker couldn’t be opened.");
      });
  };

  const deleteArtifact = (summary: ArtifactSummaryDto) => {
    vaultRequest.current += 1;
    tauriApi
      .deleteArtifact(summary.id)
      .then(() => {
        // Invalidate a vault list that started before the delete: its snapshot
        // still contains the removed row.
        vaultRequest.current += 1;
        setArtifacts((current) => current.filter((item) => item.id !== summary.id));
        setVaultLoading(false);
        setHomeNotice("Artifact deleted from this device.");
      })
      .catch(() => {
        setHomeNotice("The artifact couldn’t be deleted.");
      });
  };

  const exportArtifact = (artifact: ArtifactDto) => {
    const request = exportRequest.current + 1;
    exportRequest.current = request;
    setExportState({ kind: "exporting" });
    tauriApi
      .exportArtifactMarkdown(artifact.id)
      .then((fileName) => {
        if (request !== exportRequest.current) {
          return;
        }
        setExportState(fileName ? { kind: "saved", fileName } : { kind: "idle" });
      })
      .catch(() => {
        if (request === exportRequest.current) {
          setExportState({ kind: "error" });
        }
      });
  };

  const openSettings = () => {
    openRequest.current += 1;
    exportRequest.current += 1;
    setExportState({ kind: "idle" });
    setPreferenceError(null);
    setView({ kind: "settings" });
  };

  const savePreferences = (next: PreferencesDto) => {
    setPreferenceState("saving");
    setPreferenceError(null);
    tauriApi
      .savePreferences(next)
      .then(() => {
        setPreferences(next);
        setPreferenceState("ready");
      })
      .catch(() => {
        setPreferenceError("Preferences couldn’t be saved.");
        setPreferenceState("ready");
      });
  };

  const goHome = () => {
    openRequest.current += 1;
    exportRequest.current += 1;
    setExportState({ kind: "idle" });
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
            loading={vaultLoading}
            error={vaultError}
            onRetry={refreshVault}
            onExcavate={() => {
              openRequest.current += 1;
              setView({ kind: "consent" });
            }}
            onOpenDemo={openDemo}
            onOpenArtifact={openArtifact}
            onRescanArtifact={rescanArtifact}
            onDeleteArtifact={deleteArtifact}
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
          <SourceConsent
            defaultExclusions={preferences.defaultExclusions}
            onConfirm={startScan}
          />
        </div>
      );
      break;
    case "settings":
      content = (
        <SettingsScreen
          key={preferenceState === "loading" ? "loading" : "loaded"}
          preferences={preferences}
          state={preferenceState}
          error={preferenceError}
          onSave={savePreferences}
        />
      );
      break;
    case "excavating":
      content = (
        <ExcavationScreen
          key={scanRun}
          state={excavation}
          progress={scanProgress}
          onRetry={() => startScan(view.sourceToken, view.exclusions)}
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
            exportState={exportState}
            diff={diff}
            diffState={diffState}
            onExport={() => exportArtifact(view.artifact)}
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
              evidence={view.artifact.evidence}
              findings={view.artifact.findings}
              opportunities={view.artifact.opportunities}
              artifactId={view.artifact.id}
              sourceToken={sourceTokens.get(view.artifact.id)}
              onSelectOpportunity={(opportunityId) =>
                setView({ kind: "resurrection", artifact: view.artifact, opportunityId })
              }
            />
          </section>
        </div>
      );
      break;
    case "resurrection": {
      const plans = view.artifact.resurrections;
      const planIndex = plans.findIndex(
        (resurrection) => resurrection.opportunityId === view.opportunityId
      );
      const plan = planIndex >= 0 ? plans[planIndex] : undefined;
      const previousPlan = planIndex > 0 ? plans[planIndex - 1] : undefined;
      const nextPlan =
        planIndex >= 0 && planIndex < plans.length - 1 ? plans[planIndex + 1] : undefined;
      const openPlan = (opportunityId: string) =>
        setView({ kind: "resurrection", artifact: view.artifact, opportunityId });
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
            evidence={view.artifact.evidence}
            demo={view.artifact.demo}
            onBack={() => setView({ kind: "artifact", artifact: view.artifact })}
            onPrevious={previousPlan ? () => openPlan(previousPlan.opportunityId) : undefined}
            onNext={nextPlan ? () => openPlan(nextPlan.opportunityId) : undefined}
            previousLabel={previousPlan?.title}
            nextLabel={nextPlan?.title}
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

  const crumbs: Crumb[] = (() => {
    switch (view.kind) {
      case "home":
        return [{ label: "Vault" }];
      case "consent":
        return [{ label: "Vault", onClick: goHome }, { label: "Consent" }];
      case "settings":
        return [{ label: "Vault", onClick: goHome }, { label: "Settings" }];
      case "excavating":
        return [{ label: "Vault", onClick: goHome }, { label: "Scan" }];
      case "artifact":
        return [{ label: "Vault", onClick: goHome }, { label: view.artifact.sourceName }];
      case "resurrection": {
        const plan = view.artifact.resurrections.find(
          (candidate) => candidate.opportunityId === view.opportunityId
        );
        return [
          { label: "Vault", onClick: goHome },
          {
            label: view.artifact.sourceName,
            onClick: () => setView({ kind: "artifact", artifact: view.artifact })
          },
          { label: plan?.title ?? "Resurrection plan" }
        ];
      }
    }
  })();

  return (
    <AppShell
      demo={demo}
      crumbs={crumbs}
      onHome={goHome}
      onSettings={openSettings}
    >
      {content}
    </AppShell>
  );
}
