import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  installed: new Set<string>(),
  signedIn: new Map<string, boolean | null>(),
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
          latestVersion: "1.0.0",
          updateAvailable: false,
          updateKind: "npm",
        };
      case "engine_cli_signed_in":
        return {
          engine,
          installed: mocks.installed.has(engine),
          signedIn: mocks.signedIn.get(engine) ?? null,
          detail: null,
        };
      case "direct_apps_catalog":
        return {
          total: 1,
          apps: [
            {
              name: "Notion",
              description: "",
              url: "https://mcp.notion.com/mcp",
              app: "notion",
              icon: "",
              checked: true,
            },
            {
              name: "Asana",
              description: "",
              url: "https://mcp.asana.com/v2/mcp",
              app: "asana",
              icon: "",
              checked: false,
            },
          ],
        };
      case "direct_apps_check":
        return {
          "https://mcp.notion.com/mcp": "keyless",
          "https://mcp.asana.com/v2/mcp": "needs_app",
        };
      case "direct_apps_list":
        return [];
      case "engines_list":
        return ["claude", "codex", "grok", "agy"].map((id) => ({
          id,
          name: id,
          installed: mocks.installed.has(id),
          version: null,
          supportsImages: true,
          supportsMcp: true,
          supportsWebSearch: id !== "agy",
          modes: [],
        }));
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
  useSetupStore.setState({ welcomed: false, tabSidePending: false });
  useSpacesStore.setState({ spaces: [{ id: "s1" }], snapshotReady: true, error: null } as never);
});
afterEach(cleanup);

it("asks for one next step per engine", () => {
  const installed = { localVersion: "1", latestVersion: "1", updateAvailable: false };
  const status = (more: object) => ({
    engine: "claude",
    installed: true,
    ...installed,
    updateKind: "npm" as const,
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
  ).toBe("install");
  expect(
    engineSetupState({
      status: status({ installed: false, updateKind: null }),
      signIn: null,
      error: null,
    }),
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

it("needs a ready engine that can run Misty to start, with no way to skip", async () => {
  renderSetup();
  expect(await screen.findByRole("button", { name: "Install Claude Code" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Start using Misty" }).hasAttribute("disabled")).toBe(
    true,
  );
  expect(screen.queryByRole("button", { name: "Skip for now" })).toBeNull();
});

it("doesn't count a ready engine that can't run Misty's own work", async () => {
  mocks.installed.add("agy");
  mocks.signedIn.set("agy", true);
  renderSetup();
  expect(await screen.findByText("Can't run Misty's own work")).toBeTruthy();
  expect(screen.getByRole("button", { name: "Start using Misty" }).hasAttribute("disabled")).toBe(
    true,
  );
});

it("picks the first capable engine as the default, and lets another be chosen", async () => {
  mocks.installed.add("claude").add("codex");
  mocks.signedIn.set("claude", true).set("codex", true);
  renderSetup();
  const claude = await screen.findByRole("radio", { name: /claude/i });
  await waitFor(() => expect(claude.getAttribute("aria-checked")).toBe("true"));
  const codex = screen.getByRole("radio", { name: /codex/i });
  expect(codex.getAttribute("aria-checked")).toBe("false");
  fireEvent.click(codex);
  await waitFor(() => expect(codex.getAttribute("aria-checked")).toBe("true"));
  expect(claude.getAttribute("aria-checked")).toBe("false");
});

it("shows a signed-out engine's sign-in, and a signed-in one as ready", async () => {
  mocks.installed.add("claude").add("codex");
  mocks.signedIn.set("claude", true).set("codex", false);
  renderSetup();
  expect(await screen.findByRole("button", { name: "Sign in to Codex" })).toBeTruthy();
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Start using Misty" }).hasAttribute("disabled")).toBe(
      false,
    ),
  );
  expect(screen.queryByRole("button", { name: "Skip for now" })).toBeNull();
});

it("ends the welcome with the default engine picked", async () => {
  mocks.installed.add("claude");
  mocks.signedIn.set("claude", true);
  renderSetup();
  expect(screen.getByRole("heading", { name: "Pick your default engine" })).toBeTruthy();
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Start using Misty" }).hasAttribute("disabled")).toBe(
      false,
    ),
  );
  fireEvent.click(screen.getByRole("button", { name: "Start using Misty" }));
  await waitFor(() => expect(screen.getByTestId("where").textContent).toBe("/agents"));
  expect(useSetupStore.getState().welcomed).toBe(true);
  expect(useSetupStore.getState().tabSidePending).toBe(true);
});

it("asks someone with no Space to make one first, then picks the engine", async () => {
  const createSpace = vi.fn(async () => ({ space: { id: "s1" } }));
  useSpacesStore.setState({ spaces: [], snapshotReady: true, createSpace } as never);
  renderSetup();
  expect(screen.getByRole("heading", { name: "Make your Space" })).toBeTruthy();
  fireEvent.change(screen.getByRole("textbox", { name: "Space name" }), {
    target: { value: " Studio " },
  });
  fireEvent.click(screen.getByRole("button", { name: "Create Space" }));
  await waitFor(() => expect(createSpace).toHaveBeenCalledWith({ name: "Studio" }));
  expect(await screen.findByRole("heading", { name: "Pick your default engine" })).toBeTruthy();
});

it("joins a Space through an invite link instead", () => {
  useSpacesStore.setState({ spaces: [], snapshotReady: true } as never);
  renderSetup();
  fireEvent.change(screen.getByRole("textbox", { name: "Or join with an invite link" }), {
    target: { value: "misty://open/invite/abcdefghijklmnopqrstu" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Join" }));
  expect(screen.getByTestId("where").textContent).toBe("/invite/abcdefghijklmnopqrstu");
});

it("skips the Space step once the account has one, and never brings it back", () => {
  useSpacesStore.setState({ spaces: [{ id: "s1" }], snapshotReady: true } as never);
  renderSetup();
  expect(screen.queryByRole("heading", { name: "Make your Space" })).toBeNull();
  act(() => useSpacesStore.setState({ spaces: [] } as never));
  expect(screen.queryByRole("heading", { name: "Make your Space" })).toBeNull();
  expect(screen.getByRole("heading", { name: "Pick your default engine" })).toBeTruthy();
});

it("waits for the Spaces before deciding, then asks for one", () => {
  const load = vi.fn(async () => undefined);
  useSpacesStore.setState({ spaces: [], snapshotReady: false, load } as never);
  renderSetup();
  expect(load).toHaveBeenCalled();
  expect(screen.queryByRole("heading", { name: "Pick your default engine" })).toBeNull();
  expect(screen.queryByRole("heading", { name: "Make your Space" })).toBeNull();
  act(() => useSpacesStore.setState({ snapshotReady: true } as never));
  expect(screen.getByRole("heading", { name: "Make your Space" })).toBeTruthy();
});

it("offers Try again when the Spaces can't load, rather than skipping the step", () => {
  const load = vi.fn(async () => undefined);
  useSpacesStore.setState({ spaces: [], snapshotReady: false, error: "Offline", load } as never);
  renderSetup();
  expect(screen.queryByRole("heading", { name: "Pick your default engine" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(load).toHaveBeenCalledWith({ force: true });
});
