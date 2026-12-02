import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport } from "@misty/ui";

const mocks = vi.hoisted(() => ({
  native: true,
  confirm: vi.fn(async () => true),
  clear: vi.fn(async () => undefined),
  forget: vi.fn(),
  invoke: vi.fn(),
  choose: vi.fn(),
  path: null as string | null,
}));

vi.mock("@/features/settings", () => ({
  DesktopSettingsRow: (props: {
    label: string;
    description?: React.ReactNode;
    children: React.ReactNode;
  }) => (
    <section aria-label={props.label}>
      <p>{props.description}</p>
      {props.children}
    </section>
  ),
}));
vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@/shared/lib/confirm_action", () => ({ confirmAction: mocks.confirm }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => mocks.native }));
vi.mock("@/features/agents/shared-folders/projects_home", () => ({
  useProjectsHomePath: () => mocks.path,
  useProjectsHome: { getState: () => ({ choose: mocks.choose }) },
}));
vi.mock("./activity_api", () => ({ activityAPI: { clear: mocks.clear } }));
vi.mock("./use_run_steps", () => ({ forgetStepPictures: mocks.forget }));

import { AgentActivitySettings } from "./AgentActivitySettings";

const ui = () =>
  render(
    <>
      <AgentActivitySettings />
      <NoticeViewport />
    </>,
  );
const row = (label: string) => screen.getByRole("region", { name: label });

beforeEach(() => {
  mocks.native = true;
  mocks.path = null;
  mocks.confirm.mockReset().mockResolvedValue(true);
  mocks.clear.mockReset().mockResolvedValue(undefined);
  mocks.choose.mockReset().mockResolvedValue("/Users/ana/Projects");
  mocks.invoke
    .mockReset()
    .mockImplementation(async (command: string) =>
      command === "chat_scratch_usage" ? { bytes: 2_500_000, folders: 3, leftBehind: 2 } : 2,
    );
});
afterEach(cleanup);

describe("agent activity settings", () => {
  it("clears every step after asking", async () => {
    ui();
    fireEvent.click(screen.getByRole("button", { name: "Clear steps" }));
    await waitFor(() => expect(screen.getByText("Steps and pictures cleared.")).toBeTruthy());
    expect(mocks.clear).toHaveBeenCalled();
    expect(mocks.forget).toHaveBeenCalled();
  });

  it("keeps the steps when the person says no, and says when clearing fails", async () => {
    mocks.confirm.mockResolvedValueOnce(false);
    ui();
    fireEvent.click(screen.getByRole("button", { name: "Clear steps" }));
    await waitFor(() => expect(mocks.confirm).toHaveBeenCalled());
    expect(mocks.clear).not.toHaveBeenCalled();
    mocks.clear.mockRejectedValueOnce(new Error("locked"));
    fireEvent.click(screen.getByRole("button", { name: "Clear steps" }));
    expect(await screen.findByText("They couldn't be cleared. Try again.")).toBeTruthy();
  });

  it("chooses a projects folder and says when that fails", async () => {
    mocks.path = "/Users/ana/Code";
    ui();
    expect(screen.getByText("/Users/ana/Code")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Change…" }));
    await waitFor(() => expect(mocks.choose).toHaveBeenCalled());
    mocks.choose.mockRejectedValueOnce(new Error("No access to that folder"));
    fireEvent.click(screen.getByRole("button", { name: "Change…" }));
    expect(await screen.findByText("No access to that folder")).toBeTruthy();
  });

  it("shows how much the scratch folders hold and clears the ones left by deleted chats", async () => {
    ui();
    expect(
      await screen.findByText("2.5 MB in 3 folders, 2 of them left by deleted chats."),
    ).toBeTruthy();
    mocks.invoke.mockImplementation(async (command: string) =>
      command === "chat_scratch_usage" ? { bytes: 1_000, folders: 1, leftBehind: 0 } : 2,
    );
    fireEvent.click(screen.getByRole("button", { name: "Clear" }));
    expect(await screen.findByText("1 KB in 1 folder.")).toBeTruthy();
    expect(mocks.invoke).toHaveBeenCalledWith("chat_scratch_clear");
    expect((screen.getByRole("button", { name: "Clear" }) as HTMLButtonElement).disabled).toBe(
      true,
    );
  });

  it("says when the scratch folders' size can't be read", async () => {
    mocks.invoke.mockRejectedValue(new Error("nope"));
    ui();
    expect(await screen.findByText("Their size couldn't be read. Try again.")).toBeTruthy();
  });

  it("names large sizes in gigabytes and tiny ones in bytes", async () => {
    mocks.invoke.mockResolvedValueOnce({ bytes: 3_200_000_000, folders: 12, leftBehind: 0 });
    ui();
    expect(await screen.findByText("3.2 GB in 12 folders.")).toBeTruthy();
    cleanup();
    mocks.invoke.mockResolvedValueOnce({ bytes: 12, folders: 1, leftBehind: 1 });
    ui();
    expect(
      await screen.findByText("12 B in 1 folder, 1 of them left by deleted chats."),
    ).toBeTruthy();
  });

  it("is only for the desktop app", () => {
    mocks.native = false;
    ui();
    expect(screen.getAllByText("Available in the desktop app.")).toHaveLength(3);
    for (const name of ["Clear steps", "Choose…", "Clear"])
      expect((screen.getByRole("button", { name }) as HTMLButtonElement).disabled).toBe(true);
    expect(mocks.invoke).not.toHaveBeenCalled();
    expect(row("Projects folder")).toBeTruthy();
  });
});
