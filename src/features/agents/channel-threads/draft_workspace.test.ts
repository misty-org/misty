// @vitest-environment node
// Real private launcher, mocked native commands. No processes or repository changes.
import { beforeEach, expect, it, vi } from "vitest";
import { host, place, scope, channel } from "./private_run.test_fixtures";
import { useMistyDraftAttachments } from "@/features/agents/conversations/composer/draft_attachments";
import {
  draftWorkspace,
  workspaceChoices,
  runDraftWorkspace,
  type WorkspaceChoices,
} from "./draft_workspace";
import type { FileReviewState } from "./private_file_run";

let serial = 50;
const head = "a".repeat(40);
const topic = "b".repeat(40);
const prompt = "Review the current changes";
const branch = { name: "origin/topic", oid: topic, remote: true };
const refs = {
  head,
  current: "main",
  branches: [branch, { name: "topic", remote: false, oid: head }],
};
const choice = {
  branch: "remote/origin/topic",
  previous: false,
  model: { id: "one", name: "One", effort: "low" },
};
const draft = (planning = false) =>
  draftWorkspace({ accountId: "me", place, draft: prompt, reply: undefined, planning }, "codex");
beforeEach(() => {
  host.generation = ++serial;
  useMistyDraftAttachments.setState({ accountId: "me", generation: 4, drafts: {}, replies: {} });
  host.active.threadDrafts = { [scope]: prompt };
  host.models.mockResolvedValue([{ id: "one" }, { id: "two" }]);
  host.branches.mockResolvedValue(refs);
  host.revision.mockResolvedValue([{ sha: head }]);
  host.worktree.mockImplementation(({ thread, base }) => ({ base, folder: "/chats/" + thread }));
});
function start(options: WorkspaceChoices, previous = false) {
  const states: FileReviewState[] = [];
  const ready = vi.fn();
  const stop = runDraftWorkspace(
    options,
    { ...choice, previous },
    (state) => states.push(state),
    ready,
  );
  const latest = () => states.at(-1);
  return {
    latest,
    ready,
    stop,
    wait: async (phase: string) =>
      vi.waitFor(() => expect(latest()?.phase, latest()?.error).toBe(phase)),
  };
}
it.each([true, false])(
  "runs the precise reviewed branch in a fresh private local session, plan=%s",
  async (planning) => {
    const options = await workspaceChoices(draft(planning));
    expect(options.branches.map((b) => b.value)).toEqual([
      "head",
      "remote/origin/topic",
      "local/topic",
    ]);
    expect(host.launch).not.toHaveBeenCalled();
    expect(host.worktree).not.toHaveBeenCalled();
    const run = start(options);
    expect(() => start(options)).toThrow(/available workspace/);
    await run.wait("running");
    expect(host.branches).toHaveBeenCalledTimes(2);
    expect(host.branches).toHaveBeenCalledWith({ account: "me", folder: "/linked" });
    expect(host.worktree).toHaveBeenCalledExactlyOnceWith({
      account: "me",
      base: topic,
      url: options.url,
      thread: expect.stringMatching(/^comparison_/),
    });
    const { body } = host.launch.mock.calls[0][0];
    expect(body).toMatchObject({
      prompt,
      account: "me",
      engine: { id: "codex", model: "one", fresh: true },
      permission_mode: planning ? "plan" : "supervised",
      collaboration_mode: planning ? "plan" : "act",
      private_worktree: topic,
      context: [],
      device_contexts: [],
    });
    for (const key of [
      "agent_memory",
      "history_turns",
      "channel_id",
      "space_id",
      "computer_use",
      "browser",
      "hosted",
      "hub",
      "parent_run_id",
      "resumed_from",
    ])
      expect(body[key]).toBeUndefined();
    expect(run.ready).toHaveBeenCalledWith("/chats/" + body.conversation_id, body.conversation_id);
    expect(host.active.threadDrafts[scope]).toBe(prompt);
    await run.stop();
    expect(host.cancel).toHaveBeenCalledExactlyOnceWith(run.latest()?.runId);
    await run.wait("stopped");
  },
);
it("reopens a previous private directory without issuing a create, repair or checkout command", async () => {
  const options = await workspaceChoices(draft());
  expect(options.previous).toBeUndefined();
  expect(() => start(options, true)).toThrow(/available workspace/);
  const first = start(options);
  await first.wait("running");
  host.follow.mock.calls[0][1].onEvent({ type: "invocation.completed" });
  await first.wait("completed");
  const previous = await workspaceChoices(draft());
  expect(previous.previous?.folder).toBe(first.ready.mock.calls[0][0]);
  // Existing detached worktrees need not track later branch changes.
  host.branches.mockResolvedValue({ ...refs, branches: [] });
  const second = start(previous, true);
  await second.wait("running");
  expect(host.worktree).toHaveBeenCalledOnce();
  expect(host.launch).toHaveBeenCalledTimes(2);
  const [one, two] = host.launch.mock.calls.map(([input]) => input);
  expect(one.runId).not.toBe(two.runId);
  expect(two.body).toMatchObject({
    conversation_id: one.body.conversation_id,
    private_worktree: topic,
    engine: { fresh: true },
  });
  await second.stop();
  host.generation++;
  expect((await workspaceChoices(draft())).previous).toBeUndefined();
});
it.each(["shared", "branch", "model", "uninstalled", "host", "folder"])(
  "aborts a changed %s before starting the CLI",
  async (change) => {
    const options = await workspaceChoices(draft());
    if (change === "shared")
      host.channels.mockResolvedValue({ conversations: [{ ...channel, audience: "space" }] });
    if (change === "branch")
      host.branches.mockResolvedValue({ ...refs, branches: [{ ...branch, oid: head }] });
    if (change === "model") host.models.mockResolvedValue([]);
    if (change === "uninstalled") host.installed = false;
    if (change === "host") host.capability = false;
    if (change === "folder") host.worktree.mockResolvedValue({ base: topic, folder: "/linked" });
    const run = start(options);
    await run.wait("failed");
    expect(host.launch).not.toHaveBeenCalled();
    if (change !== "folder") expect(host.worktree).not.toHaveBeenCalled();
  },
);
it.each(["account", "profile", "space", "window", "draft", "session", "device"])(
  "rejects a changed %s after review",
  async (field) => {
    const options = await workspaceChoices(draft());
    if (field === "account") host.account = "other";
    if (field === "profile") host.profile = "other";
    if (field === "space") host.space = "other";
    if (field === "window") host.window = "other";
    if (field === "draft") host.active.threadDrafts[scope] = "another draft";
    if (field === "session") host.generation++;
    if (field === "device") host.device = "elsewhere";
    expect(() => start(options)).toThrow();
    expect(host.worktree).not.toHaveBeenCalled();
    expect(host.launch).not.toHaveBeenCalled();
  },
);
it("cancels while creating a worktree and never launches the model", async () => {
  const options = await workspaceChoices(draft());
  let done!: () => void;
  host.worktree.mockImplementation(
    ({ thread, base }) =>
      new Promise((resolve) => {
        done = () => resolve({ base, folder: "/chats/" + thread });
      }),
  );
  const run = start(options);
  await vi.waitFor(() => expect(host.worktree).toHaveBeenCalledOnce());
  await run.stop();
  done();
  await run.wait("stopped");
  expect(host.launch).not.toHaveBeenCalled();
});

it("locates only the same project clone after the user asks", async () => {
  host.requirements.mockResolvedValueOnce({ git: true });
  host.checkout.mockResolvedValue({ path: "/linked" });
  const review = draft();
  await expect(workspaceChoices(review)).rejects.toThrow(/local Git clone/);
  expect(host.checkout).not.toHaveBeenCalled();
  const options = await workspaceChoices(review, true);
  expect(host.checkout).toHaveBeenCalledExactlyOnceWith({ account: "me", url: options.url });
  expect(options.folder).toBe("/linked");
  expect(host.worktree).not.toHaveBeenCalled();
  expect(host.launch).not.toHaveBeenCalled();
});
