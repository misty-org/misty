import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { elsewherePort, invoke } from "./native_invoke";

const native = vi.hoisted(() => vi.fn(async () => "here"));
vi.mock("@tauri-apps/api/core", () => ({ invoke: native }));
vi.mock("./tauri", () => ({ hasTauriInternals: () => true }));

const folder = "ssh:tea-server:/home/ana/leaf-shop";
beforeEach(() => {
  elsewherePort.call = vi.fn(async () => "there");
});
afterEach(() => {
  elsewherePort.call = undefined;
  native.mockClear();
});

it("does the work in a folder on a server there, never here", async () => {
  expect(await invoke("project_list_dir", { root: folder })).toBe("there");
  expect(await invoke("project_paste", { request: { folder } })).toBe("there");
  expect(native).not.toHaveBeenCalled();
});

it("tells the phone where a project is, though that is on a server", async () => {
  expect(await invoke("host_request_answer", { id: "r1", answer: { folder } })).toBe("here");
  expect(elsewherePort.call).not.toHaveBeenCalled();
});
