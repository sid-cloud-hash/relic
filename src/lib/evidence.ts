import type { EvidenceDto } from "../app/model";

export function buildEvidenceIndex(items: EvidenceDto[]): Map<string, EvidenceDto> {
  return new Map(items.map((item) => [item.id, item]));
}

export function evidenceLocation(item: EvidenceDto): string {
  if (item.lineStart === null) {
    return item.relativePath;
  }
  const end = item.lineEnd ?? item.lineStart;
  return end === item.lineStart
    ? `${item.relativePath}:${item.lineStart}`
    : `${item.relativePath}:${item.lineStart}–${end}`;
}

export function evidenceSummary(item: EvidenceDto): string {
  return `${evidenceLocation(item)} — ${item.observation}`;
}

// Mirrors the backend's credential categories (persistence/sqlite.rs).
const CREDENTIAL_CATEGORIES = new Set(["secret", "secrets", "credential", "credentials"]);

/** Evidence for a possible leaked credential. Its observation is already a redacted marker. */
export function isCredentialEvidence(item: EvidenceDto): boolean {
  return CREDENTIAL_CATEGORIES.has(item.category.toLowerCase());
}
