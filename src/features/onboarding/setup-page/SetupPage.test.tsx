import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  installed: new Set<string>(),
  signedIn: new Map<string, boolean | null>(),
  recentFolders: [] as { path: string; name: string }[],
}));

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn(() => Promise.resolve()) }));
vi.mock("@/features/account/components/WelcomeNav", () => ({ WelcomeNav: () => null }));
vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: vi.fn(async (command: string, args?: { engine?: string }) => {
    const engine = args?.engine ?? "";
    switch (command) {
      case "engine_cli_status":
        return {
          engine,
          installed: mocks.installed.has(engine),
          localVersion: mocks.installed.has(engine) ? "1.0.0" : null,
        };
      case "engine_cli_signed_in":
        return {
          engine,
          installed: mocks.installed.has(engine),
          signedIn: mocks.signedIn.get(engine) ?? null,
          detail: null,
        };
      case "agent_recent_folders":
        return mocks.recentFolders;
      case "agent_file_grant_create":
        return {
          id: "g1",
          agentId: "a1",
          root: "/tmp/proj",
          caps: "read",
          label: "",
          createdAt: 0,
          revokedAt: null,
        };
      default:
        throw new Error(`unexpected ${command}`);
    }
  }),
}));

import { useSetupStore } from "@/features/account";
import { useUserStore } from "@/features/account/core";
import { resetCliStatusForTests } from "@/features/engine-config/clis/use_cli_version_status";
import { engineSetupState, usePersonalAgentsStore } from "@/features/agents";
import { disk, type FolderGrant } from "@/features/files";
import { deferred } from "@/tests/deferred";
import { useSpacesStore } from "@/features/spaces";
import { SetupPage } from "./SetupPage";

function Where() {
  return <p data-testid="where">{useLocation().pathname}</p>;
}

function renderSetup() {
  render(
    <MemoryRouter initialEntries={["/setup"]}>
      <Routes>
        <Route path="/setup" element={<SetupPage />} />
        <Route path="*" element={<Where />} />
      </Routes>
    </MemoryRouter>,
  );
}

beforeEach(() => {
  resetCliStatusForTests();
  mocks.installed.clear();
  mocks.signedIn.clear();
  mocks.recentFolders = [];
  useSetupStore.setState({ welcomed: false, tabSidePending: false });
  useSpacesStore.setState({ spaces: [{ id: "s1" }], snapshotReady: true, error: null } as never);
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

it("asks for one next step per engine", () => {
  const status = (more: object) => ({
    engine: "claude",
    installed: true,
    localVersion: "1",
    ...more,
  });
  const signIn = (signedIn: boolean | null) => ({
    engine: "claude",
    installed: true,
    signedIn,
    detail: null,
  });
  expect(engineSetupState({ status: null, signIn: null, error: null })).toBe("checking");
  expect(engineSetupState({ status: null, signIn: null, error: "boom" })).toBe("failed");
  expect(
    engineSetupState({ status: status({ installed: false }), signIn: null, error: null }),
  ).toBe("get");
  expect(engineSetupState({ status: status({}), signIn: signIn(false), error: null })).toBe(
    "sign-in",
  );
  expect(engineSetupState({ status: status({}), signIn: signIn(null), error: null })).toBe(
    "sign-in",
  );
  expect(engineSetupState({ status: status({}), signIn: null, error: null })).toBe("sign-in");
  expect(engineSetupState({ status: status({}), signIn: signIn(true), error: null })).toBe("ready");
});

it("needs a ready engine to finish, with no way to skip", async () => {
  renderSetup();
  expect(screen.getByRole("heading", { name: "Welcome to Misty" })).toBeTruthy();
  expect(await screen.findByRole("button", { name: "Get Claude Code" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Done" }).hasAttribute("disabled")).toBe(true);
  expect(screen.queryByRole("button", { name: "Skip for now" })).toBeNull();
});

it("shows signed-in engines as ready with no default picker", async () => {
  mocks.installed.add("claude").add("codex");
  mocks.signedIn.set("claude", true).set("codex", false);
  renderSetup();
  expect(await screen.findByRole("button", { name: "Sign in to Codex" })).toBeTruthy();
  expect(screen.queryByRole("radio")).toBeNull();
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Done" }).hasAttribute("disabled")).toBe(false),
  );
});

it("ends the welcome when Done is clicked", async () => {
  mocks.installed.add("claude");
  mocks.signedIn.set("claude", true);
  renderSetup();
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Done" }).hasAttribute("disabled")).toBe(false),
  );
  fireEvent.click(screen.getByRole("button", { name: "Done" }));
  await waitFor(() => expect(screen.getByTestId("where").textContent).toBe("/agents"));
  expect(useSetupStore.getState().welcomed).toBe(true);
  expect(useSetupStore.getState().tabSidePending).toBe(true);
});

it("scans and lists recent folders when Find folders is clicked", async () => {
  mocks.installed.add("claude");
  mocks.signedIn.set("claude", true);
  mocks.recentFolders = [{ path: "/Users/me/misty-org", name: "misty-org" }];
  renderSetup();
  fireEvent.click(screen.getByRole("button", { name: "Find folders" }));
  expect(await screen.findByText("misty-org")).toBeTruthy();
  expect(screen.getByText("0 selected")).toBeTruthy();
  expect(screen.getByRole("checkbox", { name: "misty-org" }).getAttribute("aria-checked")).toBe(
    "false",
  );
});

it("shows Space creation inline when the account has no Space", async () => {
  const createSpace = vi.fn(async () => ({ space: { id: "s1" } }));
  mocks.installed.add("claude");
  mocks.signedIn.set("claude", true);
  useSpacesStore.setState({ spaces: [], snapshotReady: true, createSpace } as never);
  renderSetup();
  expect(screen.getByRole("button", { name: "Done" }).hasAttribute("disabled")).toBe(true);
  fireEvent.change(screen.getByRole("textbox", { name: "Space name" }), {
    target: { value: " Studio " },
  });
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Done" }).hasAttribute("disabled")).toBe(false),
  );
  fireEvent.click(screen.getByRole("button", { name: "Done" }));
  await waitFor(() => expect(createSpace).toHaveBeenCalledWith({ name: "Studio" }));
});

it("joins a Space through an invite link", () => {
  useSpacesStore.setState({ spaces: [], snapshotReady: true } as never);
  renderSetup();
  fireEvent.click(screen.getByRole("button", { name: "Join with invite" }));
  fireEvent.change(screen.getByRole("textbox", { name: "Invite link" }), {
    target: { value: "misty://open/invite/abcdefghijklmnopqrstu" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Join" }));
  expect(screen.getByTestId("where").textContent).toBe("/invite/abcdefghijklmnopqrstu");
});

it("hides the Space section once the account has one, and never brings it back", () => {
  useSpacesStore.setState({ spaces: [{ id: "s1" }], snapshotReady: true } as never);
  renderSetup();
  expect(screen.queryByRole("textbox", { name: "Space name" })).toBeNull();
  act(() => useSpacesStore.setState({ spaces: [] } as never));
  expect(screen.queryByRole("textbox", { name: "Space name" })).toBeNull();
  expect(screen.getByRole("heading", { name: "Welcome to Misty" })).toBeTruthy();
});

it("waits for the Spaces before rendering onboarding", () => {
  const load = vi.fn(async () => undefined);
  useSpacesStore.setState({ spaces: [], snapshotReady: false, load } as never);
  renderSetup();
  expect(load).toHaveBeenCalled();
  expect(screen.queryByRole("heading", { name: "Welcome to Misty" })).toBeNull();
  act(() => useSpacesStore.setState({ snapshotReady: true } as never));
  expect(screen.getByRole("heading", { name: "Welcome to Misty" })).toBeTruthy();
  expect(screen.getByRole("textbox", { name: "Space name" })).toBeTruthy();
});

it("offers Try again when the Spaces can't load", () => {
  const load = vi.fn(async () => undefined);
  useSpacesStore.setState({ spaces: [], snapshotReady: false, error: "Offline", load } as never);
  renderSetup();
  expect(screen.queryByRole("heading", { name: "Welcome to Misty" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(load).toHaveBeenCalledWith({ force: true });
});

const agent = {
  id: "a1",
  name: "Ada",
  engine: "claude",
  enabled: true,
  owner_user_id: "owner",
  version: 1,
};
const folder = { path: "/local/alpha", name: "Alpha" };
const beta = { path: "/local/beta", name: "Beta" };
const granted = (path: string, writes = false): FolderGrant => ({
  id: "granted",
  agentId: agent.id,
  root: path,
  caps: writes ? "read_write" : "read",
  label: "",
  createdAt: 1,
  revokedAt: null,
});
const prepare = async () => {
  useUserStore.setState({ accountId: "owner" });
  usePersonalAgentsStore.setState({
    accountId: "owner",
    error: "",
    loading: false,
    agents: [
      { ...agent, id: "a3", name: "Other account", owner_user_id: "them" },
      { ...agent, id: "a4", name: "Other Space", space_id: "other" },
      agent,
      { ...agent, id: "a2", name: "Casey", engine: "codex" },
    ] as never,
    load: vi.fn(async () => undefined),
  });
  mocks.installed.add("claude").add("codex");
  mocks.signedIn.set("claude", true).set("codex", true);
  mocks.recentFolders = [folder, beta];
  const list = vi.spyOn(disk, "folderGrants").mockResolvedValue([]);
  const give = vi
    .spyOn(disk, "giveFolder")
    .mockImplementation(async ({ path, writes }) => granted(path, writes));
  renderSetup();
  fireEvent.click(screen.getByRole("button", { name: "Find folders" }));
  await screen.findByText("0 selected");
  return { list, give };
};
const selectFolder = (name: string) => fireEvent.click(screen.getByRole("checkbox", { name }));
const review = async (name = "Review folder access") => {
  const button = screen.getByRole("button", { name });
  await waitFor(() => expect(button.hasAttribute("disabled")).toBe(false));
  fireEvent.click(button);
  return within(await screen.findByRole("dialog"));
};
const done = async () => expect((await screen.findByTestId("where")).textContent).toBe("/agents");

it("gives only the chosen agent read access to the chosen folder after review", async () => {
  const { list, give } = await prepare();
  selectFolder("Alpha");
  const dialog = await review();
  expect(dialog.queryByText("Other account")).toBeNull();
  expect(dialog.queryByText("Other Space")).toBeNull();
  expect(dialog.getByText(folder.path)).toBeTruthy();
  expect(dialog.queryByText(beta.path)).toBeNull();
  expect(dialog.getByRole("checkbox", { name: /Casey/ }).getAttribute("aria-checked")).toBe(
    "false",
  );
  const confirm = dialog.getByRole("button", { name: "Grant read access" });
  expect(confirm.hasAttribute("disabled")).toBe(true);
  fireEvent.click(dialog.getByRole("checkbox", { name: /Ada/ }));
  expect(give).not.toHaveBeenCalled();
  expect(useSetupStore.getState().welcomed).toBe(false);
  fireEvent.click(confirm);
  await done();
  expect(list).toHaveBeenCalledExactlyOnceWith("a1");
  expect(give).toHaveBeenCalledExactlyOnceWith({ agentId: "a1", path: folder.path, writes: false });
});

it("can skip folders after choosing one, with no permission writes", async () => {
  const { list, give } = await prepare();
  selectFolder("Alpha");
  const dialog = await review();
  fireEvent.click(dialog.getByRole("button", { name: "Skip folders" }));
  await done();
  expect(list).not.toHaveBeenCalled();
  expect(give).not.toHaveBeenCalled();
});

it("retries only rejected pairs without recreating the Space or revealing native error details", async () => {
  const createSpace = vi.fn(async () => ({ space: { id: "created" } }));
  useSpacesStore.setState({ spaces: [], createSpace } as never);
  const { give } = await prepare();
  give.mockResolvedValueOnce(granted(folder.path)).mockRejectedValueOnce(Error("native details"));
  fireEvent.change(screen.getByRole("textbox", { name: "Space name" }), {
    target: { value: "Camp" },
  });
  selectFolder("Alpha");
  selectFolder("Beta");
  const dialog = await review("Create Space and review");
  fireEvent.click(dialog.getByRole("checkbox", { name: /Ada/ }));
  fireEvent.click(dialog.getByRole("button", { name: "Grant read access" }));
  await dialog.findByText(/Couldn’t confirm access/);
  expect(dialog.queryByText(/native details/)).toBeNull();
  expect(useSetupStore.getState().welcomed).toBe(false);
  fireEvent.click(dialog.getByRole("button", { name: "Try again" }));
  await done();
  expect(give.mock.calls.map(([item]) => item.path)).toEqual([folder.path, beta.path, beta.path]);
  expect(createSpace).toHaveBeenCalledOnce();
});

it("does not downgrade a prior grant and permits skipping a denied grant", async () => {
  const { give, list } = await prepare();
  list.mockResolvedValue([granted(folder.path, true)]);
  give.mockRejectedValue(Error("denied"));
  selectFolder("Alpha");
  selectFolder("Beta");
  const dialog = await review();
  fireEvent.click(dialog.getByRole("checkbox", { name: /Ada/ }));
  fireEvent.click(dialog.getByRole("button", { name: "Grant read access" }));
  fireEvent.click(await dialog.findByRole("button", { name: "Skip remaining" }));
  await done();
  expect(give).toHaveBeenCalledExactlyOnceWith({ agentId: "a1", path: beta.path, writes: false });
});

it("requires explicit write access and discards a prior account’s pending approval", async () => {
  const { give, list } = await prepare();
  const pending = deferred<FolderGrant[]>();
  list.mockReturnValueOnce(pending.promise);
  selectFolder("Alpha");
  const dialog = await review();
  fireEvent.click(dialog.getByRole("checkbox", { name: /Ada/ }));
  fireEvent.click(dialog.getByText("Read and write"));
  fireEvent.click(dialog.getByRole("button", { name: "Grant write access" }));
  expect(list).toHaveBeenCalledOnce();
  act(() => useUserStore.setState({ accountId: "other" }));
  await act(async () => {
    pending.resolve([]);
    await pending.promise;
  });
  expect(give).not.toHaveBeenCalled();
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(useSetupStore.getState().welcomed).toBe(false);
});

it("upgrades only the selected folder after an explicit write choice and confirmation", async () => {
  const { give, list } = await prepare();
  list.mockResolvedValue([granted(folder.path)]);
  selectFolder("Alpha");
  const dialog = await review();
  fireEvent.click(dialog.getByRole("checkbox", { name: /Ada/ }));
  fireEvent.click(dialog.getByText("Read and write"));
  expect(give).not.toHaveBeenCalled();
  fireEvent.click(dialog.getByRole("button", { name: "Grant write access" }));
  await done();
  expect(give).toHaveBeenCalledExactlyOnceWith({ agentId: "a1", path: folder.path, writes: true });
});

it("keeps folders ungranted when an agent changes during the approval and can skip", async () => {
  const { give } = await prepare();
  selectFolder("Alpha");
  const dialog = await review();
  fireEvent.click(dialog.getByRole("checkbox", { name: /Ada/ }));
  act(() => usePersonalAgentsStore.setState({ agents: [{ ...agent, version: 2 }] as never }));
  fireEvent.click(dialog.getByRole("button", { name: "Grant read access" }));
  fireEvent.click(await dialog.findByRole("button", { name: "Skip remaining" }));
  await done();
  expect(give).not.toHaveBeenCalled();
});

it("offers retry and skip when the agent list cannot be verified", async () => {
  const { give } = await prepare();
  usePersonalAgentsStore.setState({ error: "sensitive server response" });
  selectFolder("Alpha");
  const dialog = await review();
  expect(dialog.getByText(/Couldn’t verify a personal agent/)).toBeTruthy();
  expect(dialog.queryByText(/sensitive server response/)).toBeNull();
  usePersonalAgentsStore.setState({ error: "" });
  fireEvent.click(dialog.getByRole("button", { name: "Try again" }));
  expect(await dialog.findByRole("checkbox", { name: /Ada/ })).toBeTruthy();
  fireEvent.click(dialog.getByRole("button", { name: "Skip folders" }));
  await done();
  expect(give).not.toHaveBeenCalled();
});
