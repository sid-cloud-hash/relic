import { spawn, type ChildProcess } from "node:child_process";
import { fileURLToPath } from "node:url";
import { startDriver } from "./driverLifecycle.ts";
import "./wdio.conf.ts";

// WDIO logs onPrepare hook failures but can still start workers. Own the
// readiness gate outside WDIO, so a failed start cannot run a test session.
let runner: ChildProcess | undefined;
let interrupted = 0;
const interrupt = (code: number) => {
  interrupted = code;
  runner?.kill();
};
const onInterrupt = () => interrupt(130);
const onTerminate = () => interrupt(143);
process.on("SIGINT", onInterrupt);
process.on("SIGTERM", onTerminate);

try {
  const stop = await startDriver("tauri-driver", ["--port", "4444", "--native-port", "4445"], 4444, 4445);
  try {
    if (!interrupted) {
      const cli = fileURLToPath(new URL("../../node_modules/@wdio/cli/bin/wdio.js", import.meta.url));
      runner = spawn(process.execPath, [cli, "run", "tests/e2e/wdio.conf.ts", ...process.argv.slice(2)], { stdio: "inherit" });
      const code = await new Promise<number>((resolve, reject) => {
        runner?.once("error", reject);
        runner?.once("exit", (status) => resolve(status ?? 1));
      });
      process.exitCode = code;
    }
  } finally {
    await stop();
  }
} catch (error) {
  console.error(error);
  process.exitCode = 1;
} finally {
  if (interrupted) process.exitCode = interrupted;
  process.off("SIGINT", onInterrupt);
  process.off("SIGTERM", onTerminate);
}
