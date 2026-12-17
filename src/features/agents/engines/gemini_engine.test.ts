import { beforeEach, expect, it, vi } from "vitest";
import { clearCachedResources } from "@/api/cache/cached_resource";
import { engineModels, listEngineModels, listEngines, usablePick } from "./engines_api";
import { engineSetupState } from "./engine_readiness";

const native = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke: native }));
vi.mock("@/features/engine-config/channels", () => ({ OFFERED_ENGINES: ["claude", "gemini"] }));
vi.mock("@/features/engine-config/clis", () => ({ useCliVersionStatus: vi.fn() }));
vi.mock("@/features/app-windows", () => ({ spaceWindow: vi.fn() }));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: vi.fn() }));

const mode = { id: "default", label: "Supervised", kind: "asks" };
const engine = {
  id: "gemini",
  name: "Gemini CLI",
  installed: true,
  version: "0.68.0",
  supportsMcp: true,
  supportsWorkerWorktrees: true,
  supportsWorkerRepositorySelection: true,
  supportsEffort: true,
  supportsPrivateAttachments: true,
  supportsPrivateScratch: true,
  supportsPrivateWorktrees: true,
  modes: [mode, { id: "other", kind: "asks" }, { id: "auto", kind: "edits" }],
};
beforeEach(() => {
  clearCachedResources();
  native.mockReset();
});

it("offers only Gemini's supervised capability without probing or affecting other engines", async () => {
  const previous = { ...engine, id: "claude" };
  native.mockResolvedValue([engine, previous]);
  const [claude, gemini] = await listEngines();
  expect(claude).toEqual(previous);
  expect(gemini).toMatchObject({
    modes: [mode],
    supportsMcp: true,
    supportsEffort: false,
    supportsPrivateAttachments: false,
    supportsPrivateScratch: true,
    supportsWorkerWorktrees: true,
    supportsWorkerRepositorySelection: false,
    supportsPrivateWorktrees: false,
  });
  expect(native).toHaveBeenCalledExactlyOnceWith("engines_list");
});

it("disables Gemini modes when the binary is installed but too old", async () => {
  native.mockResolvedValue([{ ...engine, version: "0.67.0" }]);
  expect((await listEngines())[0]).toMatchObject({
    installed: true,
    modes: [],
    supportsMcp: false,
    supportsPrivateScratch: false,
    supportsWorkerWorktrees: false,
  });
});

it("keeps the CLI session default, including across provider changes, with no model or settings probe", async () => {
  expect(await engineModels("gemini")).toEqual([]);
  expect(await listEngineModels("gemini")).toEqual([]);
  expect(usablePick("gemini", undefined, "other-engine-model")).toBe("");
  expect(native).not.toHaveBeenCalled();
});

it("requires a compatible installation and leaves authentication to Gemini itself", () => {
  const state = (installed: boolean, localVersion: string | null) =>
    engineSetupState({
      status: { engine: "gemini", installed, localVersion },
      signIn: null,
      error: null,
    });
  expect(state(false, null)).toBe("get");
  expect(state(true, null)).toBe("get");
  expect(state(true, "0.67.0")).toBe("get");
  expect(state(true, "0.68.0")).toBe("ready");
});
