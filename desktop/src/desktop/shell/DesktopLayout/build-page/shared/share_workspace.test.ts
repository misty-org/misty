import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { testWorkspace } from "./shared.test_fixtures";
import { createSharedWorkspace, shareProblem, useShareSuggestion } from "./share_workspace";

vi.mock("@/features/agents", () => ({ shortAgo: () => "now" }));
vi.mock("@/features/agents/engine_catalog", () => ({ engineDisplayName: () => "Claude Code" }));
vi.mock("@/features/sessions", () => ({}));
const native = vi.hoisted(() => ({ suggest: vi.fn(), exportChat: vi.fn() }));
vi.mock("./shared_native", async (original) => ({
  ...(await original<object>()),
  sharedHere: native,
}));
const server = vi.hoisted(() => ({ create: vi.fn() }));
vi.mock("./shared_api", () => ({ sharedWorkspacesAPI: server }));
const keep = vi.hoisted(() => vi.fn());
vi.mock("./use_shared_workspaces", () => ({ keepSharedWorkspace: keep }));

const suggestion = { name: "Shop", repoUrl: "https://example.org/shop.git" };

beforeEach(() => {
  for (const call of [native.suggest, native.exportChat, server.create, keep]) call.mockReset();
  native.suggest.mockResolvedValue(suggestion);
  server.create.mockResolvedValue(testWorkspace());
});

describe("a project that can't be shared", () => {
  it("says what is missing, and whether it can be tried again", () => {
    expect(shareProblem(new Error("no_remote: No origin."))).toMatchObject({
      title: "This project has no Git remote",
      final: false,
    });
    expect(shareProblem(new Error("not_git: No repository.")).final).toBe(true);
    expect(shareProblem("The folder is gone.").line).toBe("The folder is gone.");
  });

  it("tries again after the remote was added", async () => {
    native.suggest.mockRejectedValueOnce("no_remote: No origin.");
    const { result } = renderHook(() => useShareSuggestion("/shop"));
    await waitFor(() => expect(result.current.problem?.final).toBe(false));
    act(() => result.current.again());
    await waitFor(() => expect(result.current.suggestion).toEqual(suggestion));
    expect(result.current.problem).toBeUndefined();
  });
});

describe("sharing", () => {
  const input = {
    account: "ana",
    spaceId: "s",
    name: "Shop",
    repo_url: suggestion.repoUrl,
    base_branch: "main",
    branch: "misty/shared/shop",
    setup: [],
    engine_id: "claude",
  };

  it("copies only the chats that were picked", async () => {
    const copy = { id: "copy", title: "One", turns: [] };
    native.exportChat.mockResolvedValue(copy);
    await createSharedWorkspace({ ...input, chats: [{ id: "one", title: "One", about: "" }] });
    expect(native.exportChat).toHaveBeenCalledExactlyOnceWith("ana", "one");
    expect(server.create).toHaveBeenCalledExactlyOnceWith(
      "s",
      expect.objectContaining({ name: "Shop", chats: [copy] }),
    );
    expect(server.create.mock.calls[0]![1]).not.toHaveProperty("account");
    expect(keep).toHaveBeenCalledWith(testWorkspace());
  });

  it("shares nothing when a picked chat can't be copied", async () => {
    native.exportChat.mockRejectedValue("It is still running.");
    await expect(
      createSharedWorkspace({ ...input, chats: [{ id: "one", title: "One", about: "" }] }),
    ).rejects.toThrow("“One” couldn’t be copied. It is still running.");
    expect(server.create).not.toHaveBeenCalled();
  });
});
