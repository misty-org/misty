import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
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
import { resetCliStatusForTests } from "@/features/engine-config/clis/use_cli_version_status";
import { engineSetupState } from "@/features/agents";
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
afterEach(cleanup);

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
  expect(screen.getByText("1 selected")).toBeTruthy();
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
