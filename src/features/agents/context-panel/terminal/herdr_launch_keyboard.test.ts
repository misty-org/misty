import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@/native/invoke";
import { terminalAPI } from "./terminal_api";

vi.mock("@/native/invoke", () => ({ invoke: vi.fn() }));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => "test" }));

const uuid = "fef09c57-afdc-4dd1-b7eb-f24901d85902";
const id = "tui-" + uuid;
const scope = '["test","profile","window","space"]';

beforeEach(() => {
  vi.mocked(invoke).mockClear();
});

it("advertises only local keyboard support on a new scoped Herdr client", async () => {
  for (const folder of ["", "/fixture"]) {
    await terminalAPI.open(id, folder, 90, 30, false, false, scope);
    expect(invoke).toHaveBeenLastCalledWith("project_terminal_open", {
      account: "test",
      id,
      folder,
      cols: 90,
      rows: 30,
      replay: false,
      attachOnly: false,
      modeScope: scope,
      herdrKeyboard: "kitty-v1",
    });
  }
});

it("never adds a capability to a restore, shell, paired, unknown or unscoped session", async () => {
  await terminalAPI.open(id, "", 90, 30);
  await terminalAPI.open(id, "", 90, 30, true, false, scope);
  await terminalAPI.open(id, "", 90, 30, false, true, scope);
  for (const client of ["mode-terminal-scratch-" + uuid, "paired-" + id, "tui-unknown", "shell"]) {
    await terminalAPI.open(client, "", 90, 30, false, false, scope);
  }
  expect(invoke).toHaveBeenCalledTimes(7);
  for (const [, payload] of vi.mocked(invoke).mock.calls) {
    expect(payload).not.toHaveProperty("herdrKeyboard");
  }
});
