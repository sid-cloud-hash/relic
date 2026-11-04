import type {
  ArtifactDto,
  CapabilityDto,
  EvidenceDto,
  FindingDto,
  GraphEdgeDto,
  GraphNodeDto,
  OpportunityDto,
  ResurrectionDto
} from "@/app/model";

export const opportunityId = "7b1d0b4e-2c3e-4f6a-9c1d-3a5b7c9d1e2f";

const manifestEvidence: EvidenceDto = {
  id: "evidence-manifest",
  category: "manifest",
  observation: "Detected npm package manifest for relic-mini-repo",
  relativePath: "package.json",
  lineStart: null,
  lineEnd: null,
  confidence: 1,
  redacted: false,
  ruleId: "manifest.detect"
};

const secretEvidence: EvidenceDto = {
  id: "evidence-secret",
  category: "secret",
  observation: "Potential credential detected [REDACTED]",
  relativePath: ".env.example",
  lineStart: 1,
  lineEnd: 1,
  confidence: 0.9,
  redacted: true,
  ruleId: "secret.detect"
};

const testEvidence: EvidenceDto = {
  id: "evidence-test",
  category: "test",
  observation: "Test file detected",
  relativePath: "src/client.test.ts",
  lineStart: 1,
  lineEnd: 12,
  confidence: 0.9,
  redacted: false,
  ruleId: "test.detect"
};

const stackFinding: FindingDto = {
  id: "finding-stack",
  claimType: "ObservedFact",
  confidence: 0.9,
  evidenceIds: ["evidence-manifest"],
  title: "Detected technology stack",
  summary: "TypeScript and npm package metadata were observed in the selected folder."
};

const dormancyFinding: FindingDto = {
  id: "finding-dormancy",
  claimType: "InferredInsight",
  confidence: 0.6,
  evidenceIds: ["evidence-test", "evidence-secret"],
  title: "Signs of dormancy",
  summary: "The activity trail suggests the client may no longer be actively maintained."
};

const capability: CapabilityDto = {
  id: "capability-1",
  claimType: "InferredInsight",
  confidence: 0.7,
  evidenceIds: ["evidence-test", "evidence-manifest"],
  name: "RelicClient",
  description: "A reusable TypeScript client module with an accompanying test file."
};

const opportunity: OpportunityDto = {
  id: opportunityId,
  claimType: "Hypothesis",
  confidence: 0.5,
  evidenceIds: ["evidence-manifest", "evidence-test", "evidence-secret"],
  title: "Product direction: RelicClient",
  rationale: "A tested TypeScript client is a concrete base for a focused revival."
};

const graphNodes: GraphNodeDto[] = [
  {
    id: "repository",
    kind: "repository",
    label: "relic-mini-repo",
    claimType: "ObservedFact",
    confidence: 1,
    evidenceIds: ["evidence-manifest", "evidence-test"]
  },
  {
    id: "capability:relic-client",
    kind: "capability",
    label: "RelicClient",
    claimType: "InferredInsight",
    confidence: 0.7,
    evidenceIds: ["evidence-test"]
  },
  {
    id: "problem:dormancy",
    kind: "problem",
    label: "Dormant client maintenance",
    claimType: "InferredInsight",
    confidence: 0.6,
    evidenceIds: ["evidence-test"]
  },
  {
    id: "audience:maintainers",
    kind: "audience",
    label: "Maintainers of small TypeScript libraries",
    claimType: "Hypothesis",
    confidence: 0.45,
    evidenceIds: ["evidence-test"]
  },
  {
    id: `product:${opportunityId}`,
    kind: "product",
    label: "RelicClient revival kit",
    claimType: "Hypothesis",
    confidence: 0.5,
    evidenceIds: ["evidence-manifest", "evidence-test"]
  },
  {
    id: "monetization:licensing",
    kind: "monetization",
    label: "Paid support and licensing",
    claimType: "Hypothesis",
    confidence: 0.4,
    evidenceIds: ["evidence-manifest"]
  },
  {
    id: "resurrection:plan",
    kind: "resurrection",
    label: "Resurrection plan",
    claimType: "Recommendation",
    confidence: 0.5,
    evidenceIds: ["evidence-test"]
  }
];

const graphEdges: GraphEdgeDto[] = [
  {
    id: "repository->capability:relic-client",
    sourceId: "repository",
    targetId: "capability:relic-client",
    relationship: "contains",
    claimType: "ObservedFact",
    confidence: 0.7,
    evidenceIds: ["evidence-manifest"]
  },
  {
    id: "capability:relic-client->problem:dormancy",
    sourceId: "capability:relic-client",
    targetId: "problem:dormancy",
    relationship: "supports",
    claimType: "InferredInsight",
    confidence: 0.6,
    evidenceIds: ["evidence-test"]
  },
  {
    id: "problem:dormancy->audience:maintainers",
    sourceId: "problem:dormancy",
    targetId: "audience:maintainers",
    relationship: "implies",
    claimType: "InferredInsight",
    confidence: 0.45,
    evidenceIds: ["evidence-test"]
  },
  {
    id: "audience:maintainers->product:relic-client",
    sourceId: "audience:maintainers",
    targetId: `product:${opportunityId}`,
    relationship: "precedes",
    claimType: "Hypothesis",
    confidence: 0.45,
    evidenceIds: ["evidence-test"]
  },
  {
    id: "product:relic-client->monetization:licensing",
    sourceId: `product:${opportunityId}`,
    targetId: "monetization:licensing",
    relationship: "enables",
    claimType: "Hypothesis",
    confidence: 0.4,
    evidenceIds: ["evidence-manifest"]
  },
  {
    id: "monetization:licensing->resurrection:plan",
    sourceId: "monetization:licensing",
    targetId: "resurrection:plan",
    relationship: "resurrects",
    claimType: "Recommendation",
    confidence: 0.4,
    evidenceIds: ["evidence-manifest"]
  }
];

export const resurrectionFixture: ResurrectionDto = {
  id: "resurrection-1",
  claimType: "Recommendation",
  confidence: 0.6,
  evidenceIds: ["evidence-manifest", "evidence-test", "evidence-secret"],
  title: "Resurrect RelicClient as a focused client library",
  narrative:
    "A maintained TypeScript client for small teams that need dependable retries and a clear upgrade path.",
  findingIds: ["finding-dormancy"],
  capabilityIds: ["capability-1"],
  opportunityIds: [opportunityId],
  opportunityId,
  productConcept: "A small, well-tested TypeScript client distributed as an npm package.",
  targetCustomer: "Maintainers of small TypeScript services that already depend on a client library.",
  problemStatement:
    "The client still carries useful behavior, but its maintenance trail has gone quiet.",
  valueProposition: "Keep a working client without rebuilding its retry and request behavior.",
  existingAssets: [
    "A reusable TypeScript client module",
    "An accompanying test file",
    "An npm package manifest"
  ],
  missingPieces: [
    "A maintained release process",
    "Documentation for new users",
    "A current dependency review"
  ],
  mvpScope: ["Restore the retry path", "Document setup", "Publish one signed release"],
  technicalRoadmap: [
    "Repair the client and its tests",
    "Add integration coverage for the retry path",
    "Publish version 1.0"
  ],
  validationExperiment:
    "Ask five former users to run the client against a test API and report setup friction.",
  assumptions: ["Former users still need a client library", "The existing tests cover the core path"],
  uncertainty: [
    "No usage telemetry is available locally.",
    "The credential finding must be reviewed before any release."
  ]
};

export const artifactFixture: ArtifactDto = {
  id: "artifact-1",
  sourceName: "relic-mini-repo",
  scannedAt: "2026-09-23T10:00:00Z",
  status: "complete",
  findings: [stackFinding, dormancyFinding],
  capabilities: [capability],
  evidence: [manifestEvidence, secretEvidence, testEvidence],
  opportunities: [opportunity],
  graph: { nodes: graphNodes, edges: graphEdges },
  resurrections: [resurrectionFixture],
  demo: false
};
