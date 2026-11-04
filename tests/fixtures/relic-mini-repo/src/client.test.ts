import { describe, expect, it } from "vitest";
import { RelicClient } from "./client";

describe("RelicClient", () => {
  it("constructs with a base URL", () => {
    const client = new RelicClient({ baseUrl: "http://localhost:8080" });
    expect(client).toBeDefined();
  });
});
