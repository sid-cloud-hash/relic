export const MAX_EXCLUSIONS = 32;
export const MAX_EXCLUSION_LENGTH = 128;
// Folders the scanner does not skip on its own (dependency and build folders
// such as node_modules, .git, dist, build, target, .venv and vendor always are).
export const COMMON_EXCLUSIONS = ["public", "assets", "examples", "out"] as const;

function hasControlCharacter(value: string): boolean {
  return [...value].some((character) => {
    const code = character.codePointAt(0) ?? 0;
    return code < 0x20 || (code >= 0x7f && code <= 0x9f);
  });
}

function isAbsolute(value: string): boolean {
  return value.startsWith("/") || /^[a-zA-Z]:/.test(value);
}

function hasInvalidSegment(value: string): boolean {
  return value.split("/").some((segment) => segment === "" || segment === "." || segment === "..");
}

export function parseExclusions(raw: string): string[] {
  const seen = new Set<string>();
  const entries: string[] = [];
  for (const entry of raw.split(/[\n,]/)) {
    const trimmed = entry.trim();
    if (trimmed.length === 0) {
      continue;
    }
    const key = trimmed.toLowerCase();
    if (!seen.has(key)) {
      seen.add(key);
      entries.push(trimmed);
    }
  }
  return entries;
}

export function validateExclusions(entries: string[]): string | null {
  if (entries.length > MAX_EXCLUSIONS) {
    return `At most ${MAX_EXCLUSIONS} exclusions can be applied to one scan.`;
  }
  if (entries.some((entry) => [...entry].length > MAX_EXCLUSION_LENGTH)) {
    return `Keep each exclusion under ${MAX_EXCLUSION_LENGTH} characters.`;
  }
  if (entries.some(hasControlCharacter)) {
    return "Exclusions cannot contain control characters.";
  }
  if (entries.some((entry) => entry.includes("\\") || entry.includes(":"))) {
    return "Exclusions cannot contain backslashes or drive letters.";
  }
  if (entries.some(isAbsolute)) {
    return "Exclusions must be relative to the selected folder.";
  }
  if (entries.some(hasInvalidSegment)) {
    return "Exclusions cannot contain empty, “.”, or “..” segments.";
  }
  return null;
}
