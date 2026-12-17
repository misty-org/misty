import { beforeEach, expect, it, vi } from "vitest";
import { savePlanToWorkspace } from "./save_plan";

const host = vi.hoisted(() => ({
  load: vi.fn(),
  createFile: vi.fn(),
  writeFile: vi.fn(),
  space: "one",
}));
vi.mock("@/features/agents/context-panel/files/files_api", () => ({ filesAPI: host }));
vi.mock("@/features/agents/shared-folders/chat_folder", () => ({
  useChatFolders: { getState: () => host },
}));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => "me" }));
vi.mock("@/features/agents/engines/engines_api", () => ({ currentSpaceKey: () => host.space }));
beforeEach(() => {
  vi.clearAllMocks();
  host.space = "one";
  host.load.mockResolvedValue({ kind: "chat", path: "/workspace/" });
});

it("reserves a new Markdown file before writing into the current conversation folder", async () => {
  await savePlanToWorkspace("thread", "review.md", "# Review\n  ");
  expect(host.load).toHaveBeenCalledWith("thread");
  expect(host.createFile).toHaveBeenCalledWith("/workspace/review.md");
  expect(host.writeFile).toHaveBeenCalledWith("/workspace/review.md", "# Review\n");
});

it("never overwrites an existing file and rejects path traversal, layout changes and missing folders", async () => {
  for (const name of [
    "../outside.md",
    "/outside.md",
    "windows\\outside.md",
    "script.sh",
    "nul.md",
  ]) {
    await expect(savePlanToWorkspace("thread", name, "# Review")).rejects.toThrow();
  }
  expect(host.load).not.toHaveBeenCalled();
  host.load.mockResolvedValueOnce({ kind: "none", path: "" });
  await expect(savePlanToWorkspace("thread", "empty.md", "plan")).rejects.toThrow();
  expect(host.createFile).not.toHaveBeenCalled();
  host.createFile.mockRejectedValueOnce(new Error("exists"));
  await expect(savePlanToWorkspace("thread", "existing.md", "plan")).rejects.toThrow("exists");
  host.load.mockImplementationOnce(async () => {
    host.space = "two";
    return { kind: "chat", path: "/elsewhere" };
  });
  await expect(savePlanToWorkspace("thread", "stale.md", "plan")).rejects.toThrow("original Space");
  expect(host.createFile).toHaveBeenCalledTimes(1);
  expect(host.writeFile).not.toHaveBeenCalled();
});
