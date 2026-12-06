export type ClaimType = "ObservedFact" | "InferredInsight" | "Hypothesis" | "Recommendation";

export type Severity = "info" | "low" | "medium" | "high";

export interface EvidenceDto {
  id: string;
  category: string;
  observation: string;
  relativePath: string;
  lineStart: number | null;
  lineEnd: number | null;
  confidence: number;
  redacted: boolean;
  ruleId: string;
  fileFingerprint: string;
}

export interface FindingDto {
  id: string;
  claimType: ClaimType;
  confidence: number;
  severity: Severity;
  recommendation: string;
  evidenceIds: string[];
  title: string;
  summary: string;
  ruleId: string;
}

export interface DependencyDto {
  id: string;
  ecosystem: string;
  name: string;
  versionReq: string;
  resolvedVersion: string | null;
  scope: string;
  direct: boolean;
  manifestPath: string;
  lineStart: number | null;
}

export interface ProfileDto {
  primaryLanguage: string;
  languages: number;
  codeFiles: number;
  testFiles: number;
  documentationFiles: number;
  configFiles: number;
  manifestFiles: number;
  entryPoints: number;
  totalLines: number;
  measuredCodeFiles: number;
  truncatedFiles: number;
  testRatio: number;
  generatedFiles: number;
}

export interface CapabilityDto {
  id: string;
  claimType: ClaimType;
  confidence: number;
  evidenceIds: string[];
  name: string;
  description: string;
}

export interface OpportunityDto {
  id: string;
  claimType: ClaimType;
  confidence: number;
  evidenceIds: string[];
  title: string;
  rationale: string;
}

export interface GraphNodeDto {
  id: string;
  claimType: ClaimType;
  confidence: number;
  evidenceIds: string[];
  label: string;
  kind: string;
  findingIds: string[];
  opportunityIds: string[];
}

export interface GraphEdgeDto {
  id: string;
  claimType: ClaimType;
  confidence: number;
  evidenceIds: string[];
  sourceId: string;
  targetId: string;
  relationship: string;
}

export interface ResurrectionDto {
  id: string;
  claimType: ClaimType;
  confidence: number;
  evidenceIds: string[];
  title: string;
  findingIds: string[];
  capabilityIds: string[];
  opportunityId: string;
  productConcept: string;
  targetCustomer: string;
  problemStatement: string;
  valueProposition: string;
  existingAssets: string[];
  missingPieces: string[];
  mvpScope: string[];
  technicalRoadmap: string[];
  validationExperiment: string;
  assumptions: string[];
  uncertainty: string[];
}

export interface ArtifactSummaryDto {
  id: string;
  sourceName: string;
  scannedAt: string;
  status: "complete" | "partial" | "empty";
  findingCount: number;
  highSeverityCount: number;
  hasPreviousScan: boolean;
}

export interface ScanProgressDto {
  phase: "discovering" | "analyzing";
  filesFound: number;
  totalFiles: number;
  bytesFound: number;
  elapsedMs: number;
}

export type ThemePreference = "system" | "light" | "dark";

export interface PreferencesDto {
  defaultExclusions: string[];
  reduceMotion: boolean;
  theme: ThemePreference;
}

export interface DiffFinding {
  title: string;
  summary: string;
  recommendation: string;
  severity: Severity;
  ruleId: string;
}

export interface DiffMetric {
  label: string;
  before: string;
  after: string;
}

export interface ArtifactDiff {
  previousScannedAt: string;
  statusBefore: string;
  statusAfter: string;
  findingsAdded: DiffFinding[];
  findingsResolved: DiffFinding[];
  dependenciesAdded: string[];
  dependenciesRemoved: string[];
  profileChanges: DiffMetric[];
  evidenceBefore: number;
  evidenceAfter: number;
}

export interface PreviewLine {
  number: number;
  text: string;
}

export interface EvidencePreview {
  relativePath: string;
  lineStart: number;
  lineEnd: number;
  lines: PreviewLine[];
  truncated: boolean;
  maskedLines: number;
}

export type ExportState =
  | { kind: "idle" }
  | { kind: "exporting" }
  | { kind: "saved"; fileName: string }
  | { kind: "error" };

export interface ArtifactDto {
  id: string;
  sourceName: string;
  scannedAt: string;
  status: "complete" | "partial" | "empty";
  findings: FindingDto[];
  capabilities: CapabilityDto[];
  evidence: EvidenceDto[];
  opportunities: OpportunityDto[];
  graph: { nodes: GraphNodeDto[]; edges: GraphEdgeDto[] };
  resurrections: ResurrectionDto[];
  dependencies: DependencyDto[];
  profile: ProfileDto | null;
  demo: boolean;
  hasPreviousScan: boolean;
}
