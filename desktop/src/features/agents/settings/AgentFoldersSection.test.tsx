import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport } from "@misty-ui/desktop";
import type * as SettingsModule from "@/features/settings";

const mocks = vi.hoisted(() => ({
  native: true,
  snapshot: vi.fn(),
  share: vi.fn(),
  forget: vi.fn(),
  confirm: vi.fn(),
  action: undefined as undefined | { label: string; onSelect: () => void },
}));

vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => mocks.native }));
vi.mock("@/shared/lib/confirmAction", () => ({ confirmAction: mocks.confirm }));
vi.mock("@/features/agents/personal/useAgentsStore", () => ({
  agentsDeviceSnapshot: mocks.snapshot,
  shareFolder: mocks.share,
  forgetFolder: mocks.forget,
}));
vi.mock("@/features/agents/plans/AgentFolderMenu", () => ({
  shareFolderWarning: "Agents will read this folder.",
}));
vi.mock("@/features/settings", async (importOriginal) => ({
  ...(await importOriginal<typeof SettingsModule>()),
  useSettingsSectionAction: (action: { label: string; onSelect: () => void } | undefined) => {
    mocks.action = action;
  },
}));

import { clearCachedResources } from "@/api/cache/cachedResource";
import { AgentFoldersSection } from "./FeatureSections";

const ui = () =>
  render(
    <>
      <AgentFoldersSection />
      <NoticeViewport />
    </>,
  );

beforeEach(() => {
  mocks.native = true;
  mocks.action = undefined;
  mocks.snapshot.mockReset().mockResolvedValue({ scopes: [{ id: "f1", displayName: "Design" }] });
  mocks.share.mockReset().mockResolvedValue(undefined);
  mocks.forget.mockReset().mockResolvedValue(undefined);
  mocks.confirm.mockReset().mockResolvedValue(true);
});
afterEach(() => {
  cleanup();
  clearCachedResources();
});

describe("AgentFoldersSection", () => {
  it("lists the folders shared with agents and stops sharing one after asking", async () => {
    ui();
    fireEvent.click(await screen.findByRole("button", { name: "Stop sharing" }));
    await waitFor(() => expect(mocks.forget).toHaveBeenCalledWith("f1"));
    expect(mocks.confirm.mock.calls[0]![0]).toContain("Stop sharing “Design” with agents?");
    expect(mocks.snapshot).toHaveBeenCalledTimes(2);
  });

  it("keeps sharing when the person says no, and says when removing fails", async () => {
    mocks.confirm.mockResolvedValueOnce(false);
    ui();
    fireEvent.click(await screen.findByRole("button", { name: "Stop sharing" }));
    await waitFor(() => expect(mocks.confirm).toHaveBeenCalled());
    expect(mocks.forget).not.toHaveBeenCalled();
    mocks.forget.mockRejectedValueOnce(new Error("busy"));
    fireEvent.click(screen.getByRole("button", { name: "Stop sharing" }));
    expect(await screen.findByText("Folder access could not be removed. Try again.")).toBeTruthy();
  });

  it("shares a new folder from the section's action, explaining a failure", async () => {
    mocks.snapshot.mockResolvedValue({ scopes: [] });
    ui();
    expect(await screen.findByText("No shared folders")).toBeTruthy();
    expect(mocks.action?.label).toBe("Share a folder");
    await act(async () => mocks.action!.onSelect());
    expect(mocks.confirm).toHaveBeenCalledWith("Agents will read this folder.", "Share a folder");
    expect(mocks.share).toHaveBeenCalled();
    mocks.share.mockRejectedValueOnce("That folder is inside Misty's data.");
    await act(async () => mocks.action!.onSelect());
    expect(await screen.findByText("That folder is inside Misty's data.")).toBeTruthy();
  });

  it("hides a native error code behind a plain line", async () => {
    mocks.snapshot.mockResolvedValue({ scopes: [] });
    mocks.share.mockRejectedValueOnce("scope_denied");
    ui();
    await screen.findByText("No shared folders");
    await act(async () => mocks.action!.onSelect());
    expect(await screen.findByText("That folder couldn’t be shared.")).toBeTruthy();
  });

  it("shows nothing outside the desktop app", () => {
    mocks.native = false;
    const { container } = ui();
    expect(container.textContent).toBe("");
    expect(mocks.action).toBeUndefined();
  });
});
