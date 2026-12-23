import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import type { Options } from "@wdio/types";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const targetRoot = process.env.CARGO_TARGET_DIR
  ? path.resolve(process.env.CARGO_TARGET_DIR)
  : path.join(repoRoot, "src-tauri", "target");
const application = path.join(
  targetRoot,
  "release",
  process.platform === "win32" ? "relic.exe" : "relic"
);

function commandExists(command: string): boolean {
  const probe = spawnSync(command, ["--help"], { stdio: "ignore", timeout: 5_000 });
  return !probe.error && probe.status === 0;
}

if (!commandExists("tauri-driver")) {
  throw new Error(
    "tauri-driver is not installed or not on PATH. Install it with " +
      "`cargo install tauri-driver --locked`, then re-run `npm run test:e2e`. " +
      "On Windows, msedgedriver must also be on PATH."
  );
}

if (!existsSync(application)) {
  throw new Error(
    `The desktop binary was not found at ${application}. ` +
      "Run `npm run tauri build` before the E2E suite."
  );
}

const port = 4444;

export const config: Options.Testrunner = {
  runner: "local",
  specs: ["./**/*.e2e.ts"],
  hostname: "127.0.0.1",
  port,
  path: "/",
  maxInstances: 1,
  capabilities: [
    {
      maxInstances: 1,
      "tauri:options": {
        application
      }
    }
  ],
  logLevel: "warn",
  framework: "mocha",
  reporters: ["spec"],
  mochaOpts: {
    ui: "bdd",
    timeout: 120_000
  },
  connectionRetryTimeout: 120_000,
  connectionRetryCount: 0
};
