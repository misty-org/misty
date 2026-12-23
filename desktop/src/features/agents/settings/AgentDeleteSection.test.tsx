import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport } from "@misty/ui";

const mocks = vi.hoisted(() => ({
  native: true,
  deleteOn: vi.fn(),
  allow: vi.fn(async () => true),
  stop: vi.fn(async () => undefined),
}));

vi.mock("@/features/files", () => ({
  disk: {
    agentDeleteOn: mocks.deleteOn,
    allowAgentDelete: mocks.allow,
    stopAgentDelete: mocks.stop,
  },
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => mocks.native }));
vi.mock("@/features/settings", () => ({
  DesktopSettingsRow: (props: { label: string; children: React.ReactNode }) => (
    <section aria-label={props.label}>{props.children}</section>
  ),
}));

import { clearCachedResources } from "@/api/cache/cached_resource";
import { AgentDeleteSection } from "./AgentDeleteSection";

const ui = () =>
  render(
    <>
      <AgentDeleteSection />
      <NoticeViewport />
    </>,
  );
const toggle = () =>
  screen
    .getByRole("region", { name: "Let agents delete files" })
    .querySelector("[role=switch]") as HTMLButtonElement;

beforeEach(() => {
  mocks.native = true;
  mocks.deleteOn.mockReset().mockResolvedValue(false);
  mocks.allow.mockClear();
  mocks.stop.mockReset().mockResolvedValue(undefined);
});
afterEach(() => {
  cleanup();
  clearCachedResources();
});

describe("AgentDeleteSection", () => {
  it("offers Try again when the permission can't be read", async () => {
    mocks.deleteOn.mockRejectedValueOnce(new Error("nope"));
    ui();
    fireEvent.click(await screen.findByRole("button", { name: "Try again" }));
    expect(await screen.findByRole("region", { name: "Let agents delete files" })).toBeTruthy();
  });

  it("lets agents delete for good, and stops them again", async () => {
    ui();
    await screen.findByRole("region", { name: "Let agents delete files" });
    mocks.deleteOn.mockResolvedValue(true);
    fireEvent.click(toggle());
    await waitFor(() => expect(mocks.allow).toHaveBeenCalled());
    await waitFor(() => expect(toggle().getAttribute("aria-checked")).toBe("true"));
    fireEvent.click(toggle());
    await waitFor(() => expect(mocks.stop).toHaveBeenCalled());
  });

  it("says when a change fails", async () => {
    mocks.deleteOn.mockResolvedValue(true);
    mocks.stop.mockRejectedValue(new Error("denied"));
    ui();
    await screen.findByRole("region", { name: "Let agents delete files" });
    fireEvent.click(toggle());
    expect(await screen.findByText("That couldn’t be changed. Try again.")).toBeTruthy();
  });

  it("shows nothing outside the desktop app", () => {
    mocks.native = false;
    const { container } = ui();
    expect(container.textContent).toBe("");
  });
});
