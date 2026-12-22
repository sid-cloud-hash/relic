import { useEffect, useRef, useState, type JSX } from "react";
import { AppShell, type Crumb } from "./app/AppShell";
import { errorCode } from "./app/errors";
import type { ArtifactDto, ArtifactSummaryDto, ExportState, ScanProgressDto } from "./app/model";
import type { AppView } from "./app/view";
import { ResurrectionView } from "./app/ResurrectionView";
import { tauriApi } from "./app/tauri";
import { useArtifactDiff } from "./app/useArtifactDiff";
import { useDroppedSource } from "./app/useDroppedSource";
import { usePreferences } from "./app/usePreferences";
import { useVault } from "./app/useVault";
import { ArtifactReport } from "./features/artifact/ArtifactReport";
import { ExcavationScreen, type ExcavationState } from "./features/excavation/ExcavationScreen";
import { SourceConsent } from "./features/excavation/SourceConsent";
import { HomeScreen } from "./features/home/HomeScreen";
import { SettingsScreen } from "./features/settings/SettingsScreen";
import { parseExclusions } from "./lib/exclusions";

export { THEME_CACHE_KEY } from "./app/usePreferences";
export type { AppView } from "./app/view";

export default function App() {
  const [view, setView] = useState<AppView>({ kind: "home" });
  const {
    artifacts,
    setArtifacts,
    vaultLoading,
    setVaultLoading,
    vaultError,
    setVaultError,
    refreshVault,
    invalidateVault
  } = useVault();
  const { preferences, preferenceState, preferenceError, setPreferenceError, savePreferences } =
    usePreferences();
  const [homeNotice, setHomeNotice] = useState<string | null>(null);
  const [excavation, setExcavation] = useState<ExcavationState>({ kind: "running" });
  const [scanProgress, setScanProgress] = useState<ScanProgressDto | null>(null);
  const [scanRun, setScanRun] = useState(0);
  const [exportState, setExportState] = useState<ExportState>({ kind: "idle" });
  const [sourceTokens, setSourceTokens] = useState<Map<string, string>>(() => new Map());
  // The skip list typed on the New scan screen; null until edited, so the
  // saved defaults apply. Dropped folders and rescans use it too.
  const [skipText, setSkipText] = useState<string | null>(null);
  const [scanNotice, setScanNotice] = useState<string | null>(null);
  // Invalidate delayed report and rescan responses when the user changes views.
  const openRequest = useRef(0);
  const rescanPickerPending = useRef(false);
  const scanRequest = useRef(0);
  // A native scan can outlive the screen that started it.
  const activeScan = useRef<number | null>(null);
  const exportRequest = useRef(0);
  // A save dialog can outlive the report view. Keep the native request
  // pending independently of per-report success/error feedback.
  const exportPending = useRef(false);
  const [exportInFlight, setExportInFlight] = useState(false);

  const skipEntries = () => parseExclusions(skipText ?? preferences.defaultExclusions.join("\n"));

  const scanIsBusy = () => {
    if (activeScan.current === null) return false;
    setScanNotice("A scan is already running.");
    return true;
  };

  const startScan = (sourceToken: string, exclusions: string[] = []) => {
    if (scanIsBusy()) return;
    setScanNotice(null);
    const request = scanRequest.current + 1;
    scanRequest.current = request;
    activeScan.current = request;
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
        invalidateVault();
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
      })
      .finally(() => {
        // Keep blocking even after cancellation until the native call has settled.
        if (request === activeScan.current) {
          activeScan.current = null;
          setScanNotice(null);
        }
      });
  };

  // Taking the token clears the staged drop; a busy scan leaves it discarded.
  useDroppedSource((token) => { startScan(token, skipEntries()); });

  const activeArtifact =
    view.kind === "artifact" || view.kind === "resurrection" ? view.artifact : null;
  const { diff, diffState } = useArtifactDiff(activeArtifact);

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


  // A folder picked this session can be scanned again directly. Otherwise the
  // renderer has no way back to the folder, so the picker opens for it.
  const rescanArtifact = (target: { id: string; sourceName: string }) => {
    if (rescanPickerPending.current || scanIsBusy()) return;
    const token = sourceTokens.get(target.id);
    if (token) {
      startScan(token, skipEntries());
      return;
    }
    const request = ++openRequest.current;
    rescanPickerPending.current = true;
    setHomeNotice(`Choose the ${target.sourceName} folder to rescan it.`);
    tauriApi
      .selectSourceDirectory()
      .then((picked) => {
        if (request !== openRequest.current) return;
        if (picked) {
          startScan(picked, skipEntries());
        } else {
          setHomeNotice(`Rescan of ${target.sourceName} was cancelled.`);
        }
      })
      .catch((error) => {
        if (request !== openRequest.current) return;
        setHomeNotice(
          errorCode(error) === "UnsupportedSource"
            ? "That folder can’t be scanned. Choose another one."
            : "The folder picker couldn’t be opened."
        );
      })
      .finally(() => {
        rescanPickerPending.current = false;
      });
  };

  const deleteArtifact = (summary: ArtifactSummaryDto) => {
    invalidateVault();
    tauriApi
      .deleteArtifact(summary.id)
      .then(() => {
        // Invalidate a vault list that started before the delete: its snapshot
        // still contains the removed row.
        invalidateVault();
        setArtifacts((current) => current.filter((item) => item.id !== summary.id));
        setVaultLoading(false);
        setHomeNotice("Report deleted from this PC.");
      })
      .catch(() => {
        setHomeNotice("The report couldn’t be deleted.");
      });
  };

  const exportArtifact = (artifact: ArtifactDto) => {
    if (artifact.demo || exportPending.current) return;
    exportPending.current = true;
    setExportInFlight(true);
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
      })
      .finally(() => {
        exportPending.current = false;
        setExportInFlight(false);
      });
  };

  const openSettings = () => {
    openRequest.current += 1;
    exportRequest.current += 1;
    setExportState({ kind: "idle" });
    setPreferenceError(null);
    setView({ kind: "settings" });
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
            exportState={exportInFlight ? { kind: "exporting" } : exportState}
            diff={diff}
            diffState={diffState}
            sourceToken={sourceTokens.get(view.artifact.id)}
            onExport={() => { exportArtifact(view.artifact); }}
            onRescan={view.artifact.demo ? undefined : () => { rescanArtifact(view.artifact); }}
            onSelectOpportunity={(opportunityId) => {
              openRequest.current += 1;
              setView({ kind: "resurrection", artifact: view.artifact, opportunityId });
            }}
          />
        </div>
      );
      break;
    case "resurrection":
      content = (
        <ResurrectionView
          artifact={view.artifact}
          opportunityId={view.opportunityId}
          onOpenPlan={(opportunityId) => {
            setView({ kind: "resurrection", artifact: view.artifact, opportunityId });
          }}
          onBackToReport={() => { setView({ kind: "artifact", artifact: view.artifact }); }}
        />
      );
      break;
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
      {view.kind !== "excavating" && scanNotice ? (
        <p className="quiet-notice" role="status">{scanNotice}</p>
      ) : null}
      {content}
    </AppShell>
  );
}
