import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  installed: new Set<string>(),
  signedIn: new Map<string, boolean | null>(),
}));

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn(() => Promise.resolve()) }));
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
  useSetupStore.setState({ welcomed: false });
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

const button = (name: string) => screen.getByRole<HTMLButtonElement>("button", { name });
const heading = (name: string) => screen.queryByRole("heading", { name });

it("needs a ready engine to go on, with no way to skip", async () => {
  renderSetup();
  expect(heading("Set up your agents")).toBeTruthy();
  expect(await screen.findByRole("button", { name: "Get Claude Code" })).toBeTruthy();
  expect(button("Continue").disabled).toBe(true);
  expect(screen.queryByRole("button", { name: /skip/i })).toBeNull();
});

it("shows signed-in engines as ready with no default picker", async () => {
  mocks.installed.add("claude").add("codex");
  mocks.signedIn.set("claude", true).set("codex", false);
  renderSetup();
  expect(await screen.findByRole("button", { name: "Sign in to Codex" })).toBeTruthy();
  expect(screen.queryByRole("radio")).toBeNull();
  await waitFor(() => expect(button("Continue").disabled).toBe(false));
});

it("walks through notifications & basics to the phone step, with back navigation", async () => {
  mocks.installed.add("claude");
  mocks.signedIn.set("claude", true);
  renderSetup();
  await waitFor(() => expect(button("Continue").disabled).toBe(false));
  fireEvent.click(button("Continue"));
  expect(heading("Notifications and basics")).toBeTruthy();
  const notifSwitch = screen.getByRole("switch", { name: "Desktop notifications" });
  expect(notifSwitch).toBeTruthy();
  fireEvent.click(notifSwitch);
  fireEvent.click(button("Continue"));
  expect(heading("Use Misty on your phone")).toBeTruthy();
  expect(useSetupStore.getState().welcomed).toBe(false);
  fireEvent.click(button("Back"));
  expect(heading("Notifications and basics")).toBeTruthy();
  fireEvent.click(button("Back"));
  expect(heading("Set up your agents")).toBeTruthy();
  await waitFor(() => expect(button("Continue").disabled).toBe(false));
  fireEvent.click(button("Continue"));
  fireEvent.click(button("Continue"));
  fireEvent.click(button("Done"));
  await waitFor(() => expect(screen.getByTestId("where").textContent).toBe("/build"));
  expect(useSetupStore.getState().welcomed).toBe(true);
});

it("makes the first Space, then goes on to the agents", async () => {
  const createSpace = vi.fn(async () => ({ space: { id: "s1" } }));
  useSpacesStore.setState({ spaces: [], snapshotReady: true, createSpace } as never);
  renderSetup();
  expect(button("Create Space").disabled).toBe(true);
  fireEvent.change(screen.getByRole("textbox", { name: "Name" }), {
    target: { value: " Studio " },
  });
  fireEvent.click(button("Create Space"));
  await waitFor(() => expect(heading("Set up your agents")).toBeTruthy());
  expect(createSpace).toHaveBeenCalledWith({ name: "Studio" });
});

it("stays on the Space and says why when it can't be made", async () => {
  const createSpace = vi.fn(async () => {
    throw new Error("You're offline.");
  });
  useSpacesStore.setState({ spaces: [], snapshotReady: true, createSpace } as never);
  renderSetup();
  fireEvent.change(screen.getByRole("textbox", { name: "Name" }), { target: { value: "Studio" } });
  fireEvent.click(button("Create Space"));
  expect(await screen.findByText("You're offline.")).toBeTruthy();
  expect(heading("Create your Space")).toBeTruthy();
  await waitFor(() => expect(button("Create Space").disabled).toBe(false));
});

it("joins a Space through an invite link", () => {
  useSpacesStore.setState({ spaces: [], snapshotReady: true } as never);
  renderSetup();
  fireEvent.click(button("Join with an invite"));
  const link = screen.getByRole("textbox", { name: "Invite link" });
  fireEvent.change(link, { target: { value: "nope" } });
  fireEvent.click(button("Continue"));
  expect(screen.getByText("That isn't an invite link.")).toBeTruthy();
  fireEvent.change(link, { target: { value: "misty://open/invite/abcdefghijklmnopqrstu" } });
  fireEvent.click(button("Continue"));
  expect(screen.getByTestId("where").textContent).toBe("/invite/abcdefghijklmnopqrstu");
});

it("leaves out the Space step once the account has one, and never brings it back", () => {
  renderSetup();
  expect(heading("Create your Space")).toBeNull();
  act(() => useSpacesStore.setState({ spaces: [] } as never));
  expect(heading("Create your Space")).toBeNull();
  expect(heading("Set up your agents")).toBeTruthy();
});

it("waits for the Spaces before rendering onboarding", () => {
  const load = vi.fn(async () => undefined);
  useSpacesStore.setState({ spaces: [], snapshotReady: false, load } as never);
  renderSetup();
  expect(load).toHaveBeenCalled();
  expect(heading("Create your Space")).toBeNull();
  act(() => useSpacesStore.setState({ snapshotReady: true } as never));
  expect(heading("Create your Space")).toBeTruthy();
});

it("offers Try again when the Spaces can't load", () => {
  const load = vi.fn(async () => undefined);
  useSpacesStore.setState({ spaces: [], snapshotReady: false, error: "Offline", load } as never);
  renderSetup();
  expect(heading("Create your Space")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(load).toHaveBeenCalledWith({ force: true });
});
