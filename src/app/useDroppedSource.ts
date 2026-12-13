import { useEffect, useRef } from "react";
import type { Callback } from "../lib/callback";
import { tauriApi } from "./tauri";

export function useDroppedSource(onDrop: Callback<[token: string]>) {
  const dropHandler = useRef(onDrop);

  // Keeps the poller below on the latest state without restarting its timer.
  useEffect(() => {
    dropHandler.current = onDrop;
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
}
