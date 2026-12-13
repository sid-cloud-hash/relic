import { useEffect, useRef, useState } from "react";
import type { ArtifactSummaryDto } from "./model";
import { tauriApi } from "./tauri";

// The saved-report list. invalidateVault makes a list still in flight stale.
export function useVault() {
  const [artifacts, setArtifacts] = useState<ArtifactSummaryDto[]>([]);
  const [vaultLoading, setVaultLoading] = useState(true);
  const [vaultError, setVaultError] = useState<string | null>(null);
  const vaultRequest = useRef(0);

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

  const invalidateVault = () => {
    vaultRequest.current += 1;
  };

  return {
    artifacts,
    setArtifacts,
    vaultLoading,
    setVaultLoading,
    vaultError,
    setVaultError,
    refreshVault,
    invalidateVault
  };
}
