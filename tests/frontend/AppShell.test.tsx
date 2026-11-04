import { render, screen } from "@testing-library/react";
import { AppShell } from "@/app/AppShell";

it("identifies the product and its local-only posture", () => {
  render(<AppShell><div>Specimen content</div></AppShell>);
  expect(screen.getByText("RE.LIC")).toBeInTheDocument();
  expect(screen.getByText(/local-first archaeology/i)).toBeInTheDocument();
});
