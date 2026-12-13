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
import { ArtifactReport } from "./features/artifact/ArtifactReport";
import { ExcavationScreen, type ExcavationState } from "./features/excavation/ExcavationScreen";
import { SourceConsent } from "./features/excavation/SourceConsent";
import { HomeScreen } from "./features/home/HomeScreen";
import { ResurrectionPlan } from "./features/resurrection/ResurrectionPlan";
import { SettingsScreen } from "./features/settings/SettingsScreen";
import { parseExclusions } from "./lib/exclusions";
import type { Callback } from "./lib/callback";

export const THEME_CACHE_KEY = "relic-theme";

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
    failed: boolean;
  } | null>(null);
  const [sourceTokens, setSourceTokens] = useState<Map<string, string>>(() => new Map());
  // The skip list typed on the New scan screen; null until edited, so the
  // saved defaults apply. Dropped folders and rescans use it too.
  const [skipText, setSkipText] = useState<string | null>(null);
  const [scanNotice, setScanNotice] = useState<string | null>(null);
  const dropHandler = useRef<Callback<[token: string]>>(() => undefined);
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
          setVaultError("Saved reports couldn’t be read.");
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
    if (preferenceState !== "loading") {
      try {
        window.localStorage.setItem(THEME_CACHE_KEY, preferences.theme);
      } catch {
        // The cache only avoids a flash on start-up.
      }
    }
  }, [preferences.reduceMotion, preferences.theme, preferenceState]);

  const skipEntries = () => parseExclusions(skipText ?? preferences.defaultExclusions.join("\n"));

  const startScan = (sourceToken: string, exclusions: string[] = []) => {
    setScanNotice(null);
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

  const scanRunning = view.kind === "excavating" && excavation.kind === "running";

  // Keeps the poller below on the latest state without restarting its timer.
  useEffect(() => {
    dropHandler.current = (token) => {
      if (scanRunning) {
        // Taking the token clears the staged drop, so it is simply discarded.
        setScanNotice("A scan is already running.");
        return;
      }
      startScan(token, skipEntries());
    };
  });

  // A dropped folder is staged in Rust. Polling is the only way the renderer
  // learns about it, and it receives an opaque token rather than the path.
  // shortcut: drops of a file or several folders are ignored in Rust without a
  // signal, so no "Drop one folder" notice is possible; add one if Rust reports it.
  useEffect(() => {
    let active = true;
    const timer = window.setInterval(() => {
      tauriApi
        .takeDroppedSource()
        .then((token) => {
          if (active && token) {
            dropHandler.current(token);
          }
        })
        .catch(() => undefined);
    }, 900);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, []);

  const activeArtifact =
    view.kind === "artifact" || view.kind === "resurrection" ? view.artifact : null;
  const activeArtifactId = activeArtifact?.id ?? null;
  const activeHasPreviousScan = activeArtifact?.hasPreviousScan ?? false;
  const diff =
    activeArtifactId && diffResult?.artifactId === activeArtifactId
      ? diffResult.diff
      : null;
  const diffState: "idle" | "loading" | "ready" | "error" =
    !activeArtifactId || !activeHasPreviousScan
      ? "idle"
      : diffResult?.artifactId !== activeArtifactId
        ? "loading"
        : diffResult.failed
          ? "error"
          : "ready";

  useEffect(() => {
    if (!activeArtifactId || !activeHasPreviousScan) {
      return;
    }
    let active = true;
    tauriApi
      .compareArtifact(activeArtifactId)
      .then((result) => {
        if (active) {
          setDiffResult({ artifactId: activeArtifactId, diff: result, failed: false });
        }
      })
      .catch(() => {
        if (active) {
          setDiffResult({ artifactId: activeArtifactId, diff: null, failed: true });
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
        setHomeNotice("That report is no longer saved on this PC.");
        refreshVault();
      })
      .catch(() => {
        if (request === openRequest.current) {
          setHomeNotice("That report couldn’t be opened.");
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
          setHomeNotice("The sample report couldn’t be opened.");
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
          setVaultError("Saved reports couldn’t be read.");
          setVaultLoading(false);
        }
      });
  };

  // A folder picked this session can be scanned again directly. Otherwise the
  // renderer has no way back to the folder, so the picker opens for it.
  const rescanArtifact = (target: { id: string; sourceName: string }) => {
    const token = sourceTokens.get(target.id);
    if (token) {
      startScan(token, skipEntries());
      return;
    }
    setHomeNotice(`Choose the ${target.sourceName} folder to rescan it.`);
    tauriApi
      .selectSourceDirectory()
      .then((picked) => {
        if (picked) {
          startScan(picked, skipEntries());
        } else {
          setHomeNotice(`Rescan of ${target.sourceName} was cancelled.`);
        }
      })
      .catch((error) => {
        setHomeNotice(
          errorCode(error) === "UnsupportedSource"
            ? "That folder can’t be scanned. Choose another one."
            : "The folder picker couldn’t be opened."
        );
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
        setHomeNotice("Report deleted from this PC.");
      })
      .catch(() => {
        setHomeNotice("The report couldn’t be deleted.");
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
            Back to reports
          </button>
          <SourceConsent
            defaultExclusions={preferences.defaultExclusions}
            exclusionText={skipText ?? preferences.defaultExclusions.join("\n")}
            onExclusionTextChange={setSkipText}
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
          onBack={goHome}
        />
      );
      break;
    case "excavating":
      content = (
        <ExcavationScreen
          key={scanRun}
          state={excavation}
          progress={scanProgress}
          notice={scanNotice}
          onRetry={() => { startScan(view.sourceToken, view.exclusions); }}
          onCancel={cancelExcavation}
        />
      );
      break;
    case "artifact":
      content = (
        <div className="view-stack artifact-view">
          <button type="button" className="button button-quiet" onClick={goHome}>
            Back to reports
          </button>
          <ArtifactReport
            artifact={view.artifact}
            exportState={exportState}
            diff={diff}
            diffState={diffState}
            sourceToken={sourceTokens.get(view.artifact.id)}
            onExport={() => { exportArtifact(view.artifact); }}
            onRescan={view.artifact.demo ? undefined : () => { rescanArtifact(view.artifact); }}
            onSelectOpportunity={(opportunityId) => {
              setView({ kind: "resurrection", artifact: view.artifact, opportunityId });
            }}
          />
        </div>
      );
      break;
    case "resurrection": {
      const plans = view.artifact.resurrections;
      const plan = plans.find((resurrection) => resurrection.opportunityId === view.opportunityId);
      const planIndex = plan ? plans.indexOf(plan) : -1;
      const previousPlan = planIndex > 0 ? plans[planIndex - 1] : undefined;
      const nextPlan =
        planIndex >= 0 && planIndex < plans.length - 1 ? plans[planIndex + 1] : undefined;
      const openPlan = (opportunityId: string) => {
        setView({ kind: "resurrection", artifact: view.artifact, opportunityId });
      };
      content = plan ? (
        <div className="view-stack">
          <button
            type="button"
            className="button button-quiet"
            onClick={() => { setView({ kind: "artifact", artifact: view.artifact }); }}
          >
            Back to report
          </button>
          <ResurrectionPlan
            resurrection={plan}
            evidence={view.artifact.evidence}
            demo={view.artifact.demo}
            onBack={() => { setView({ kind: "artifact", artifact: view.artifact }); }}
            onPrevious={previousPlan ? () => { openPlan(previousPlan.opportunityId); } : undefined}
            onNext={nextPlan ? () => { openPlan(nextPlan.opportunityId); } : undefined}
            previousLabel={previousPlan?.title}
            nextLabel={nextPlan?.title}
          />
        </div>
      ) : (
        <section className="placeholder-view" aria-label="Plan unavailable">
          <p className="eyebrow">Product idea</p>
          <h1>Plan unavailable</h1>
          <p className="quiet-note">This plan isn’t part of the saved report.</p>
          <button
            type="button"
            className="button"
            onClick={() => { setView({ kind: "artifact", artifact: view.artifact }); }}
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
        return [{ label: "Reports" }];
      case "consent":
        return [{ label: "Reports", onClick: goHome }, { label: "New scan" }];
      case "settings":
        return [{ label: "Reports", onClick: goHome }, { label: "Settings" }];
      case "excavating":
        return [{ label: "Reports", onClick: goHome }, { label: "Scan" }];
      case "artifact":
        return [{ label: "Reports", onClick: goHome }, { label: view.artifact.sourceName }];
      case "resurrection": {
        const plan = view.artifact.resurrections.find(
          (candidate) => candidate.opportunityId === view.opportunityId
        );
        return [
          { label: "Reports", onClick: goHome },
          {
            label: view.artifact.sourceName,
            onClick: () => { setView({ kind: "artifact", artifact: view.artifact }); }
          },
          { label: plan?.title ?? "Plan" }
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
