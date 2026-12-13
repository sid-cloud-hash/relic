/** Returns a DOM lookup the test expects to succeed, failing loudly if it did not. */
export function present<T>(value: T | null): T {
  if (value === null) {
    throw new Error("Expected the element to be in the document");
  }
  return value;
}
