import { readFileSync } from "node:fs";
import { fireEvent, screen } from "@testing-library/react";

/** The fake key planted in the mini-repo fixture, so tests can prove it is never shown. */
export const fixtureSecret = readFileSync(
  "tests/fixtures/relic-mini-repo/.env.example",
  "utf8"
)
  .split("=")[1]
  .trim();

export function expand(title: string): void {
  fireEvent.click(screen.getByRole("button", { name: `Expand ${title}` }));
}
