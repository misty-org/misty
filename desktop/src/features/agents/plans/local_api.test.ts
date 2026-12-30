import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", async () => {
  const { fakeInvoke } =
    await import("@/features/agents/tools/run-state/fake_misty_db.test_support");
  return { invoke: fakeInvoke };
});
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
import { setRunStateAccount } from "@/features/agents/tools/run-state/documents";
import { rows } from "@/features/agents/tools/run-state/fake_misty_db.test_support";
import { localCollaborationAPI as api } from "./local_api";

beforeEach(() => {
  rows.clear();
  setRunStateAccount("me");
});

describe("opening a chat", () => {
  it("a chat with nothing saved reads as missing, so its draft modes stay", async () => {
    await expect(api.get("new")).rejects.toThrow();
  });

  it("modes persist, and no account means nothing is read or written", async () => {
    await api.setMode("chat", "plan");
    await api.setPermissionMode("chat", "auto");
    expect(await api.get("chat")).toEqual({ mode: "plan", permissionMode: "auto" });
    await expect(api.setMode("chat", "bad" as never)).rejects.toThrow();
    setRunStateAccount("");
    await expect(api.get("chat")).rejects.toThrow();
  });

  it("keeps an engine's own permission mode ids, and refuses anything that isn't one", async () => {
    await api.setPermissionMode("chat", "plan");
    expect(await api.get("chat")).toMatchObject({ permissionMode: "plan" });
    await api.setPermissionMode("chat", "acceptEdits");
    expect(await api.get("chat")).toMatchObject({ permissionMode: "acceptEdits" });
    await api.setPermissionMode("chat", "");
    expect(await api.get("chat")).toMatchObject({ permissionMode: "" });
    await expect(api.setPermissionMode("chat", "accept edits")).rejects.toThrow();
    await expect(api.setPermissionMode("chat", "x".repeat(65))).rejects.toThrow();
  });
});
