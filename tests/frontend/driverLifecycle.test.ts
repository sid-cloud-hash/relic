// @vitest-environment node
import { createServer } from "node:net";
import { expect, it } from "vitest";
import { startDriver } from "../e2e/driverLifecycle";

async function reservePort() {
  const server = createServer();
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const address = server.address();
  if (!address || typeof address === "string") throw new Error("No test port");
  return { port: address.port, close: () => new Promise<void>((resolve) => server.close(() => { resolve(); })) };
}

it("waits for a locally spawned test driver to report ready, then stops it", async () => {
  const first = await reservePort();
  const second = await reservePort();
  await first.close();
  await second.close();
  // Test-owned stand-in, not an actual Tauri or Edge WebDriver session.
  const args = ["-e", `require("node:http").createServer((req,res) => {
    res.setHeader("Content-Type","application/json");
    res.end(JSON.stringify({value:{ready:true}}));
  }).listen(${first.port},"127.0.0.1")`];
  const stop = await startDriver(process.execPath, args, first.port, second.port, 5_000);
  try {
    const response = await fetch(`http://127.0.0.1:${first.port}/status`);
    expect(await response.json()).toEqual({ value: { ready: true } });
  } finally {
    await stop();
  }
  await expect(fetch(`http://127.0.0.1:${first.port}/status`)).rejects.toThrow();
});

it("does not start a driver when its port is already occupied", async () => {
  const first = await reservePort();
  const second = await reservePort();
  await second.close();
  try {
    await expect(startDriver(process.execPath, ["-e", "process.exit(1)"], first.port, second.port))
      .rejects.toThrow("is unavailable");
  } finally {
    await first.close();
  }
});

it("fails promptly if the test-owned driver exits before readiness", async () => {
  const first = await reservePort();
  const second = await reservePort();
  await first.close();
  await second.close();
  await expect(startDriver(process.execPath, ["-e", "process.exit(7)"], first.port, second.port, 5_000))
    .rejects.toThrow("exit 7");
});

it("cleans up a child that never becomes ready", async () => {
  const first = await reservePort();
  const second = await reservePort();
  await first.close();
  await second.close();
  await expect(startDriver(process.execPath, ["-e", "setInterval(() => {}, 1000)"], first.port, second.port, 300))
    .rejects.toThrow("did not report ready");
});
