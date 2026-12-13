import type { ArtifactDto } from "./model";

export type AppView =
  | { kind: "home" }
  | { kind: "consent" }
  | { kind: "settings" }
  | { kind: "excavating"; sourceToken: string; exclusions: string[] }
  | { kind: "artifact"; artifact: ArtifactDto }
  | { kind: "resurrection"; artifact: ArtifactDto; opportunityId: string };
