import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { SettingsScreen } from "../../src/features/settings/SettingsScreen";

const basePreferences = { defaultExclusions: [], reduceMotion: false, theme: "system" as const };

describe("SettingsScreen", () => {
  it("explains that preferences stay on this device", () => {
    render(
      <SettingsScreen
        preferences={basePreferences}
        state="ready"
        error={null}
        onSave={vi.fn()}
      />
    );

    expect(screen.getByRole("heading", { name: "Settings" })).toBeVisible();
    expect(screen.getByText(/these preferences stay on this device/i)).toBeVisible();
    expect(screen.getByLabelText(/default exclusions/i)).toBeVisible();
    expect(screen.getByRole("checkbox", { name: /reduce motion/i })).not.toBeChecked();
  });

  it("saves normalized exclusions and the motion preference", () => {
    const onSave = vi.fn();
    render(
      <SettingsScreen
        preferences={{ defaultExclusions: ["dist"], reduceMotion: false, theme: "system" }}
        state="ready"
        error={null}
        onSave={onSave}
      />
    );

    fireEvent.change(screen.getByLabelText(/default exclusions/i), {
      target: { value: "dist\ntarget, target\n" }
    });
    fireEvent.click(screen.getByRole("checkbox", { name: /reduce motion/i }));
    fireEvent.click(screen.getByRole("button", { name: /save preferences/i }));

    expect(onSave).toHaveBeenCalledWith({
      defaultExclusions: ["dist", "target"],
      reduceMotion: true,
      theme: "system"
    });
  });

  it("blocks saving invalid exclusions", () => {
    const onSave = vi.fn();
    render(
      <SettingsScreen
        preferences={basePreferences}
        state="ready"
        error={null}
        onSave={onSave}
      />
    );

    const tooMany = Array.from({ length: 33 }, (_, index) => `skip-${index}`).join("\n");
    fireEvent.change(screen.getByLabelText(/default exclusions/i), {
      target: { value: tooMany }
    });

    expect(screen.getByRole("alert")).toHaveTextContent(/at most 32 exclusions/i);
    expect(screen.getByRole("button", { name: /save preferences/i })).toBeDisabled();
    expect(onSave).not.toHaveBeenCalled();
  });

  it.each([
    ["x".repeat(129), /under 128 characters/i],
    ["logs\\private", /backslashes or drive letters/i],
    ["C:cache", /backslashes or drive letters/i],
    ["/etc", /relative to the selected folder/i],
    ["docs/../private", /cannot contain empty/i],
    ["docs//private", /cannot contain empty/i]
  ])("blocks saving the invalid exclusion %s", (value, message) => {
    const onSave = vi.fn();
    render(
      <SettingsScreen
        preferences={basePreferences}
        state="ready"
        error={null}
        onSave={onSave}
      />
    );

    fireEvent.change(screen.getByLabelText(/default exclusions/i), {
      target: { value }
    });

    expect(screen.getByRole("alert")).toHaveTextContent(message);
    expect(screen.getByRole("button", { name: /save preferences/i })).toBeDisabled();
    expect(onSave).not.toHaveBeenCalled();
  });

  it("accepts exclusions at the length and nesting boundaries", () => {
    const onSave = vi.fn();
    render(
      <SettingsScreen
        preferences={basePreferences}
        state="ready"
        error={null}
        onSave={onSave}
      />
    );

    fireEvent.change(screen.getByLabelText(/default exclusions/i), {
      target: { value: `${"x".repeat(128)}\npackages/app/build` }
    });

    expect(screen.queryByRole("alert")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /save preferences/i }));

    expect(onSave).toHaveBeenCalledWith({
      defaultExclusions: ["x".repeat(128), "packages/app/build"],
      reduceMotion: false,
      theme: "system"
    });
  });

  it("shows a loading state instead of stale fields", () => {
    render(
      <SettingsScreen
        preferences={basePreferences}
        state="loading"
        error={null}
        onSave={vi.fn()}
      />
    );

    expect(screen.getByRole("status")).toHaveTextContent(/loading preferences/i);
    expect(screen.queryByLabelText(/default exclusions/i)).toBeNull();
  });

  it("announces save progress and completion in order", () => {
    const onSave = vi.fn();
    const { rerender } = render(
      <SettingsScreen
        preferences={basePreferences}
        state="ready"
        error={null}
        onSave={onSave}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: /save preferences/i }));
    expect(onSave).toHaveBeenCalledTimes(1);

    rerender(
      <SettingsScreen
        preferences={basePreferences}
        state="saving"
        error={null}
        onSave={onSave}
      />
    );
    expect(screen.getByRole("button", { name: /saving preferences/i })).toBeDisabled();
    expect(screen.queryByText("Preferences saved.")).toBeNull();

    rerender(
      <SettingsScreen
        preferences={basePreferences}
        state="ready"
        error={null}
        onSave={onSave}
      />
    );
    expect(screen.getByRole("status")).toHaveTextContent("Preferences saved.");
  });

  it("surfaces a save failure as an alert", () => {
    render(
      <SettingsScreen
        preferences={basePreferences}
        state="ready"
        error="Preferences couldn’t be saved."
        onSave={vi.fn()}
      />
    );

    expect(screen.getByRole("alert")).toHaveTextContent(/couldn’t be saved/i);
  });

  it("goes back at once without edits and asks before dropping unsaved ones", () => {
    const onBack = vi.fn();
    render(
      <SettingsScreen
        preferences={basePreferences}
        state="ready"
        error={null}
        onSave={vi.fn()}
        onBack={onBack}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: "Back to reports" }));
    expect(onBack).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("checkbox", { name: /reduce motion/i }));
    expect(screen.getByText("Unsaved changes")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Back to reports" }));
    expect(onBack).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("alertdialog")).toHaveTextContent(/unsaved changes/i);

    fireEvent.click(screen.getByRole("button", { name: "Keep editing" }));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Back to reports" }));
    fireEvent.click(screen.getByRole("button", { name: "Discard changes" }));
    expect(onBack).toHaveBeenCalledTimes(2);
  });
});
