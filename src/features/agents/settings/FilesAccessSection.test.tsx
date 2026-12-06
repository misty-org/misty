import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport } from "@misty/ui";

const mocks = vi.hoisted(() => ({
  native: true,
  granted: vi.fn(),
  deleteOn: vi.fn(),
  grant: vi.fn(async () => "on"),
  allow: vi.fn(async () => undefined),
  stop: vi.fn(async () => undefined),
  invoke: vi.fn(async () => undefined),
}));

vi.mock("@/features/files", () => ({
  disk: {
    granted: mocks.granted,
    agentDeleteOn: mocks.deleteOn,
    grant: mocks.grant,
    allowAgentDelete: mocks.allow,
    stopAgentDelete: mocks.stop,
  },
}));
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => mocks.native }));
vi.mock("@/features/settings", () => ({
  DesktopSettingsRow: (props: { label: string; children: React.ReactNode }) => (
    <section aria-label={props.label}>{props.children}</section>
  ),
  DesktopSettingsRowSkeleton: () => <p>Rows loading</p>,
}));

import { clearCachedResources } from "@/api/cache/cached_resource";
import { FilesAccessSection } from "./FilesAccessSection";

const ui = () =>
  render(
    <>
      <FilesAccessSection />
      <NoticeViewport />
    </>,
  );
const toggle = (label: string) =>
  screen.getByRole("region", { name: label }).querySelector("[role=switch]") as HTMLButtonElement;

beforeEach(() => {
  mocks.native = true;
  mocks.granted.mockReset().mockResolvedValue("off");
  mocks.deleteOn.mockReset().mockResolvedValue(false);
  mocks.grant.mockClear();
  mocks.invoke.mockClear();
  mocks.allow.mockClear();
  mocks.stop.mockReset().mockResolvedValue(undefined);
});
afterEach(() => {
  cleanup();
  clearCachedResources();
});

describe("FilesAccessSection", () => {
  it("offers Try again when the permissions can't be read", async () => {
    mocks.granted.mockRejectedValueOnce(new Error("nope"));
    ui();
    fireEvent.click(await screen.findByRole("button", { name: "Try again" }));
    expect(
      await screen.findByRole("region", { name: "Files can open this computer" }),
    ).toBeTruthy();
  });

  it("lets Files open this computer, then offers agent deletes", async () => {
    ui();
    await screen.findByRole("region", { name: "Files can open this computer" });
    expect(screen.queryByRole("region", { name: "Let agents delete files" })).toBeNull();
    mocks.granted.mockResolvedValue("on");
    fireEvent.click(toggle("Files can open this computer"));
    await waitFor(() => expect(mocks.grant).toHaveBeenCalled());
    await screen.findByRole("region", { name: "Let agents delete files" });
    mocks.deleteOn.mockResolvedValue(true);
    fireEvent.click(toggle("Let agents delete files"));
    await waitFor(() => expect(mocks.allow).toHaveBeenCalled());
  });

  it("takes the disk grant back and stops agent deletes", async () => {
    mocks.granted.mockResolvedValue("on");
    mocks.deleteOn.mockResolvedValue(true);
    ui();
    await screen.findByRole("region", { name: "Let agents delete files" });
    fireEvent.click(toggle("Files can open this computer"));
    await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("files_grant_revoke"));
    await waitFor(() => expect(toggle("Let agents delete files").disabled).toBe(false));
    fireEvent.click(toggle("Let agents delete files"));
    await waitFor(() => expect(mocks.stop).toHaveBeenCalled());
  });

  it("says when a change fails", async () => {
    mocks.granted.mockResolvedValue("on");
    mocks.stop.mockRejectedValue(new Error("denied"));
    mocks.deleteOn.mockResolvedValue(true);
    ui();
    await screen.findByRole("region", { name: "Let agents delete files" });
    fireEvent.click(toggle("Let agents delete files"));
    expect(await screen.findByText("That couldn’t be changed. Try again.")).toBeTruthy();
  });

  it("shows nothing outside the desktop app", () => {
    mocks.native = false;
    const { container } = ui();
    expect(container.textContent).toBe("");
  });
});
