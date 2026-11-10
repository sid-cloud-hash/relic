import type { EvidenceDto } from "@/app/model";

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
