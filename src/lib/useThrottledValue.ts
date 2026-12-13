import { useEffect, useRef, useState } from "react";

/**
 * Returns `value` delayed so repeated changes update at most once per
 * `intervalMs`. The visible value can update immediately; this hook is for
 * screen-reader announcements, which would otherwise queue on every progress
 * tick. A change of `flushKey` (such as a new phase) updates at once.
 */
export function useThrottledValue<T>(value: T, intervalMs: number, flushKey?: unknown): T {
  const [throttled, setThrottled] = useState(value);
  const lastRef = useRef<number | null>(null);
  const keyRef = useRef(flushKey);

  useEffect(() => {
    if (keyRef.current !== flushKey) {
      keyRef.current = flushKey;
      lastRef.current = null;
    }
    const elapsed = lastRef.current === null ? intervalMs : Date.now() - lastRef.current;
    const timer = window.setTimeout(
      () => {
        lastRef.current = Date.now();
        setThrottled(value);
      },
      Math.max(0, intervalMs - elapsed)
    );
    return () => { window.clearTimeout(timer); };
  }, [value, intervalMs, flushKey]);

  return throttled;
}
