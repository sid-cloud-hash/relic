import { spawn } from "node:child_process";
import { createServer } from "node:net";
import { setTimeout as delay } from "node:timers/promises";
import { performance } from "node:perf_hooks";

const host = "127.0.0.1";

async function assertPortFree(port: number): Promise<void> {
  await new Promise<void>((resolve, reject) => {
    const server = createServer();
    server.once("error", () => reject(new Error(`WebDriver port ${port} is unavailable. Close the existing driver first.`)));
    server.listen(port, host, () => server.close((error) => error ? reject(error) : resolve()));
  });
}

export async function startDriver(
  command: string,
  args: string[],
  port: number,
  nativePort: number,
  timeoutMs = 30_000
): Promise<() => Promise<void>> {
  // Do not connect to (or stop) a driver belonging to another test session.
  await assertPortFree(port);
  await assertPortFree(nativePort);
  const child = spawn(command, args, { stdio: "inherit" });
  let ended = false;
  let failure = "";
  const exit = new Promise<void>((resolve) => {
    child.once("error", (error) => {
      ended = true;
      failure = error.message;
      resolve();
    });
    child.once("exit", (code, signal) => {
      ended = true;
      failure = `exit ${code ?? signal}`;
      resolve();
    });
  });
  const stop = async () => {
    if (!ended) child.kill();
    await Promise.race([exit, delay(3_000, undefined, { ref: false })]);
    if (!ended) {
      child.kill("SIGKILL");
      await Promise.race([exit, delay(3_000, undefined, { ref: false })]);
    }
    if (!ended) throw new Error("Could not stop the WebDriver child process.");
  };

  const deadline = performance.now() + timeoutMs;
  try {
    while (performance.now() < deadline) {
      if (ended) throw new Error(`tauri-driver stopped: ${failure}`);
      try {
        const remaining = deadline - performance.now();
        if (remaining <= 0) break;
        const response = await fetch(`http://${host}:${port}/status`, {
          signal: AbortSignal.timeout(Math.max(1, Math.min(1_000, Math.ceil(remaining))))
        });
        const status = await response.json();
        if (!ended && response.ok && status?.value?.ready === true && performance.now() < deadline) return stop;
      } catch {
        // The intermediary can listen before the native driver is ready.
      }
      const remaining = deadline - performance.now();
      if (remaining > 0) await delay(Math.min(100, remaining));
    }
    throw new Error(`tauri-driver did not report ready within ${timeoutMs} ms.`);
  } catch (error) {
    await stop();
    throw error;
  }
}
