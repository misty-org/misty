// @vitest-environment node
// Exercise the actual local document -> review -> launcher -> native command
// boundary. No network, subprocesses, credentials, or shared chat mutations.
import { expect, it, vi } from "vitest";
import { host, place, scope, channel, thread } from "./private_run.test_fixtures";
import { uploadMistyImage } from "@/features/agents/conversations/composer/misty_image_attachments";
import { useMistyDraftAttachments } from "@/features/agents/conversations/composer/draft_attachments";
import {
  captureFileReview,
  providerForFileReview,
  runPrivateFiles,
  type FileReviewState,
} from "./private_file_run";

import { handoffDraft, handoffTargets, startHandoff } from "./portable_handoff";
import { handoffPreview } from "./handoff_history";
import { comparisonOptions, modelPickerModelKey } from "./comparison_providers";
import {
  comparisonDraft,
  providerDraft,
  selectProviders,
  selectComparisonClone,
  startComparisons,
} from "./model_comparison";

async function prepare(draft = "Read these", planning = false) {
  const file = await uploadMistyImage(
    new File(["private contents"], "notes.md", { type: "text/markdown" }),
    {},
  );
  URL.revokeObjectURL(file.previewUrl);
  const files = [file];
  useMistyDraftAttachments.setState({
    accountId: "me",
    generation: 1,
    drafts: { t: files },
    replies: {},
  });
  host.active.threadDrafts = { [scope]: draft };
  const review = captureFileReview({
    place,
    accountId: "me",
    draft,
    files,
    reply: undefined,
    planning,
  });
  const states: FileReviewState[] = [];
  const expectedProvider = host.agent.engine;
  return {
    review,
    file,
    latest: () => states.at(-1),
    run: () => runPrivateFiles(review, expectedProvider, (s) => states.push(s)),
  };
}

it.each(["claude", "codex"])(
  "delivers the private model rendition to %s and displays local output only",
  async (engine) => {
    host.agent.engine = engine;
    const { run, file, latest } = await prepare();
    expect(host.launch).not.toHaveBeenCalled();
    run();
    await vi.waitFor(() => expect(latest()).toMatchObject({ phase: "running" }));
    expect(host.channels).toHaveBeenCalledWith("s");
    expect(host.list).toHaveBeenCalledWith("s", "c");
    const { runId, body } = host.launch.mock.calls[0][0];
    expect(body).toMatchObject({
      account: "me",
      prompt: "Read these",
      engine: { id: engine },
      permission_mode: "supervised",
      engine_mode: "manual",
      private_attachments: true,
      context: [],
      device_contexts: [],
      attachment_ids: [file.id],
      attachments: [
        {
          id: file.id,
          name: "notes.md",
          mime_type: "text/plain",
          data_url: "data:text/plain;base64," + btoa("private contents"),
        },
      ],
    });
    expect(body.conversation_id).toMatch(/^conversation_/);
    for (const field of [
      "agent_memory",
      "agent_kit",
      "history_turns",
      "space_id",
      "computer_use",
      "browser",
      "hosted",
      "hub",
    ])
      expect(body[field]).toBeUndefined();
    expect(body.engine.channel).toBeUndefined();
    expect(host.follow).toHaveBeenCalledWith("agent-run:" + runId, expect.any(Object));
    const { onEvent } = host.follow.mock.calls[0][1];
    onEvent({ type: "response.delta", delta: "Local answer" });
    onEvent({ type: "invocation.completed" });
    expect(latest()).toMatchObject({ phase: "completed", message: { content: "Local answer" } });
    expect(host.detach).toHaveBeenCalledTimes(1);
    expect(host.cancel).not.toHaveBeenCalled();
    expect(host.active.conversations).toEqual([]);
  },
);
it("shows the prompt for file-only plan requests and stops the native run", async () => {
  const { run, latest, review } = await prepare("", true);
  const stop = run();
  await vi.waitFor(() => expect(host.launch).toHaveBeenCalled());
  const { body, runId } = host.launch.mock.calls[0][0];
  expect(body.prompt).toBe(review.prompt);
  expect(review.prompt).toBe("Review the attached files.");
  expect(body.permission_mode).toBe("plan");
  await stop();
  expect(host.cancel).toHaveBeenCalledWith(runId);
  expect(latest()?.phase).toBe("stopped");
});
it.each([
  "shared",
  "invite",
  "permissions",
  "other account",
  "session",
  "other Space",
  "window",
  "profile",
  "remote",
  "changed",
  "missing",
  "unsupported",
  "uninstalled",
])("rejects %s and preserves drafts", async (change) => {
  const { run, file, latest } = await prepare();
  if (change === "shared")
    host.channels.mockResolvedValue({ conversations: [{ ...channel, audience: "space" }] });
  if (change === "invite")
    host.list.mockResolvedValue({ threads: [{ ...thread, members: ["guest"] }] });
  if (change === "permissions")
    host.channels.mockResolvedValue({ conversations: [{ ...channel, permissions: [] }] });
  if (change === "other account") host.account = "other";
  if (change === "session") host.generation++;
  if (change === "other Space") host.space = "other";
  if (change === "window") host.window = "other";
  if (change === "profile") host.profile = "other";
  if (change === "remote") host.device = "remote";
  if (change === "changed") host.active.threadDrafts[scope] = "New prompt";
  if (change === "missing") host.documents.clear();
  if (change === "unsupported") host.agent.engine = "grok";
  if (change === "uninstalled") host.installed = false;
  run();
  await vi.waitFor(() =>
    expect(latest()).toMatchObject({ phase: "failed", error: expect.any(String) }),
  );
  expect(host.launch).not.toHaveBeenCalled();
  expect(useMistyDraftAttachments.getState().drafts.t).toEqual([file]);
});
it("cancels if the Space changes during native launch", async () => {
  host.launch.mockImplementation(() => {
    host.space = "other";
  });
  const { run, latest } = await prepare();
  run();
  await vi.waitFor(() => expect(latest()?.phase).toBe("failed"));
  expect(host.cancel).toHaveBeenCalledWith(host.launch.mock.calls[0][0].runId);
  expect(host.follow).not.toHaveBeenCalled();
});
it("drops stale responses and cancels when the account changes", async () => {
  const { run, latest } = await prepare();
  run();
  await vi.waitFor(() => expect(host.follow).toHaveBeenCalled());
  host.generation++;
  host.follow.mock.calls[0][1].onEvent({ type: "response.delta", delta: "wrong session" });
  await vi.waitFor(() => expect(host.cancel).toHaveBeenCalledTimes(1));
  expect(latest()?.message.content).toBe("");
});

it("pins the provider the person was shown before sharing files", async () => {
  const { run, latest } = await prepare();
  host.agent.engine = "claude";
  run();
  await vi.waitFor(() => expect(latest()?.error).toMatch(/CLI changed/));
  expect(host.launch).not.toHaveBeenCalled();
});
it("does not report stopped before a delayed start is actually cancelled", async () => {
  let release!: () => void;
  host.launch.mockImplementation(
    () =>
      new Promise<void>((resolve) => {
        release = resolve;
      }),
  );
  const { run, latest } = await prepare();
  const stop = run();
  await vi.waitFor(() => expect(host.launch).toHaveBeenCalledOnce());
  const stopped = stop();
  expect(latest()?.phase).toBe("preparing");
  release();
  await stopped;
  expect(host.cancel).toHaveBeenCalledWith(host.launch.mock.calls[0][0].runId);
  expect(latest()?.phase).toBe("stopped");
  expect(host.follow).not.toHaveBeenCalled();
});
it("keeps Stop available when cancellation fails and allows a retry", async () => {
  host.cancel.mockRejectedValueOnce(new Error("native host busy"));
  const { run, latest } = await prepare();
  const stop = run();
  await vi.waitFor(() => expect(host.follow).toHaveBeenCalledOnce());
  await stop();
  expect(latest()).toMatchObject({
    phase: "running",
    error: expect.stringContaining("Try Stop again"),
  });
  await stop();
  expect(host.cancel).toHaveBeenCalledTimes(2);
  expect(latest()?.phase).toBe("stopped");
});
it("cancels the local process if event subscription fails", async () => {
  host.follow.mockImplementation(() => {
    throw new Error("Could not subscribe");
  });
  const { run, latest } = await prepare();
  run();
  await vi.waitFor(() => expect(latest()?.phase).toBe("failed"));
  expect(latest()?.error).toBe("Could not subscribe");
  expect(host.cancel).toHaveBeenCalledWith(host.launch.mock.calls[0][0].runId);
});

it("stops accepting results after a roster ownership change", async () => {
  const { run, latest } = await prepare();
  run();
  await vi.waitFor(() => expect(host.follow).toHaveBeenCalled());
  host.agent.owner_user_id = "other";
  host.follow.mock.calls[0][1].onEvent({ type: "response.delta", delta: "ignored" });
  await vi.waitFor(() => expect(latest()?.phase).toBe("failed"));
  expect(host.cancel).toHaveBeenCalledOnce();
  expect(latest()?.message.content).toBe("");
});

it.each([false, undefined])(
  "will not run on a host without private file validation (%s)",
  async (capability) => {
    const { run, latest, review } = await prepare();
    expect(await providerForFileReview(review)).toBe("codex");
    // An old host would ignore private_attachments and use ordinary tools.
    host.capability = capability;
    await expect(providerForFileReview(review)).rejects.toThrow("updated Misty desktop");
    run();
    await vi.waitFor(() => expect(latest()?.phase).toBe("failed"));
    expect(host.launch).not.toHaveBeenCalled();
    expect(host.follow).not.toHaveBeenCalled();
    expect(host.documents.size).toBe(1);
  },
);

const base = "a".repeat(40);
const checkout = { url: "https://github.com/org/repo", folder: "/linked", base };
function comparison(planning = false, files: Parameters<typeof comparisonDraft>[0]["files"] = []) {
  useMistyDraftAttachments.setState({
    accountId: "me",
    generation: 4,
    drafts: files.length ? { t: files } : {},
    replies: {},
  });
  host.active.threadDrafts = { [scope]: "Inspect the tests" };
  host.checkout.mockResolvedValue({ path: "/linked" });
  host.models.mockResolvedValue([{ id: "one" }, { id: "two" }]);
  host.revision.mockResolvedValue([{ sha: base }]);
  host.worktree.mockImplementation(({ thread }) => ({ base, folder: "/chats/" + thread }));
  const review = comparisonDraft(
    { accountId: "me", place, files, draft: "Inspect the tests", planning, reply: undefined },
    "codex",
    ["one", "two"].map((id) => ({ id, name: id, effort: "" })),
  );
  const rows: Record<string, FileReviewState> = {};
  const start = (targets = review.targets) =>
    startComparisons(
      review,
      checkout,
      targets,
      (target, next) => {
        rows[target.id] = next;
      },
      vi.fn(),
      files.length ? { review, checkout } : undefined,
    );
  return { review, rows, start };
}

it.each([true, false])(
  "runs each selection in its own local checkout with plan=%s and no shared context",
  async (planning) => {
    const { review, rows, start } = comparison(planning);
    expect(await selectComparisonClone(review, checkout.url)).toEqual(checkout);
    expect(host.worktree).not.toHaveBeenCalled();
    expect(host.launch).not.toHaveBeenCalled();
    const handles = start();
    await vi.waitFor(() => expect(host.follow, rows.one?.error).toHaveBeenCalledTimes(2));
    expect(host.worktree).toHaveBeenCalledTimes(2);
    expect(new Set(review.targets.map((target) => target.thread)).size).toBe(2);
    expect(new Set(host.launch.mock.calls.map(([call]) => call.runId)).size).toBe(2);
    for (const target of review.targets) {
      expect(host.worktree).toHaveBeenCalledWith({
        account: "me",
        thread: target.thread,
        url: checkout.url,
        base,
      });
      const { body } = host.launch.mock.calls.find(
        ([call]) => call.body.model_id === target.id,
      )![0];
      expect(body).toMatchObject({
        account: "me",
        conversation_id: target.thread,
        prompt: "Inspect the tests",
        permission_mode: planning ? "plan" : "supervised",
        engine_mode: planning ? "plan" : "manual",
        collaboration_mode: planning ? "plan" : "act",
        private_worktree: base,
        context: [],
        attachments: [],
        engine: { id: "codex", model: target.id, fresh: true },
      });
      for (const key of [
        "space_id",
        "agent_kit",
        "browser",
        "computer_use",
        "agent_memory",
        "private_attachments",
        "hub",
      ])
        expect(body[key]).toBeUndefined();
      expect(JSON.stringify(body)).not.toContain("/linked");
      expect(JSON.stringify(body)).not.toContain(checkout.url);
    }
    await handles[0].stop();
    expect(host.cancel).toHaveBeenCalledExactlyOnceWith(rows.one.runId);
    expect(rows.one.phase).toBe("stopped");
    expect(rows.two.phase, rows.two.error).toBe("running");
    expect(host.active.threadDrafts[scope]).toBe("Inspect the tests");
  },
);

it("keeps successful models running and retries only the failed checkout under its original ID", async () => {
  const { review, rows, start } = comparison();
  host.worktree.mockRejectedValueOnce(new Error("Could not create checkout"));
  start();
  await vi.waitFor(() => expect(rows.two.phase, rows.two.error).toBe("running"));
  expect(rows.one.phase).toBe("failed");
  const successful = rows.two.runId;
  start([review.targets[0]]);
  await vi.waitFor(() => expect(rows.one.phase).toBe("running"));
  expect(rows.two.runId).toBe(successful);
  expect(host.launch).toHaveBeenCalledTimes(2);
  expect(host.worktree.mock.calls[0]).toEqual(host.worktree.mock.calls[2]);
});

it.each([
  "old host",
  "unlisted model",
  "changed HEAD",
  "shared channel",
  "different Space",
  "edited draft",
])("blocks model comparison before creating worktrees on %s", async (reason) => {
  const { rows, start } = comparison();
  if (reason === "old host") host.capability = undefined;
  if (reason === "unlisted model") host.models.mockResolvedValue([{ id: "one" }]);
  if (reason === "changed HEAD") host.revision.mockResolvedValue([{ sha: "b".repeat(40) }]);
  if (reason === "shared channel")
    host.channels.mockResolvedValue({ conversations: [{ ...channel, audience: "space" }] });
  start();
  if (reason === "different Space") host.space = "other";
  if (reason === "edited draft") host.active.threadDrafts[scope] = "Changed";
  await vi.waitFor(() => expect(rows.one.phase).toBe("failed"));
  expect(rows.two.phase).toBe("failed");
  expect(host.worktree).not.toHaveBeenCalled();
  expect(host.launch).not.toHaveBeenCalled();
});

it("never launches in the original checkout or another model's worktree", async () => {
  const { review, rows, start } = comparison();
  host.worktree
    .mockResolvedValueOnce({ base, folder: "/linked" })
    .mockResolvedValueOnce({ base, folder: "/chats/" + review.targets[0].thread });
  start();
  await vi.waitFor(() => expect(rows.one.phase).toBe("failed"));
  expect(rows.two.phase).toBe("failed");
  expect(host.launch).not.toHaveBeenCalled();
});

function portable(planning = false) {
  comparison(planning);
  const target = { ...channel, id: "d", agent_id: "other" };
  host.channels.mockResolvedValue({ conversations: [channel, target] });
  const messages = [
    {
      row: { kind: "person", id: "original", thread_id: "t", sender_user_id: "me" },
      text: "First task",
    },
  ];
  const entry = { place, loaded: true, pending: [], live: {}, hasOlder: false, messages };
  const session = { accountId: "me", generation: host.generation };
  host.history.mockReturnValue({
    threads: { t: entry },
    channels: { c: { place, referenceSession: session, threads: [thread] } },
  });
  const open = () =>
    handoffDraft(
      { accountId: "me", place, draft: "Inspect the tests", planning, reply: undefined },
      "codex",
    );
  return { entry, open, session, target };
}

it.each([true, false])(
  "hands the reviewed prompt to a fresh local CLI, retaining original history and plan=%s",
  async (planning) => {
    const { open, entry } = portable(planning);
    const history = JSON.stringify(entry);
    const review = open();
    const [target] = await handoffTargets(review);
    expect(target.engine).toBe("claude");
    const preview = handoffPreview(review, target, "loaded", 4096);
    expect(host.launch).not.toHaveBeenCalled();
    let latest: FileReviewState | undefined;
    const stop = startHandoff(review, target, "loaded", 4096, preview.prompt, (next) => {
      latest = next;
    });
    await vi.waitFor(() => expect(host.follow, latest?.error).toHaveBeenCalledOnce());
    const { body } = host.launch.mock.calls[0][0];
    expect(body).toMatchObject({
      account: "me",
      private_scratch: true,
      conversation_id: expect.stringMatching(/^scratch_/),
      prompt: preview.prompt,
      permission_mode: planning ? "plan" : "supervised",
      collaboration_mode: planning ? "plan" : "act",
      engine: { id: "claude", model: "one", fresh: true },
      context: [],
      attachments: [],
      apps_connected: false,
    });
    for (const key of [
      "space_id",
      "agent_kit",
      "agent_memory",
      "hub",
      "private_worktree",
      "private_attachments",
      "channel_id",
      "history_turns",
      "browser",
    ])
      expect(body[key]).toBeUndefined();
    expect(body.prompt).toContain("First task");
    expect(body.prompt).toMatch(/Inspect the tests$/);
    expect(JSON.stringify(entry)).toBe(history);
    expect(host.active.threadDrafts[scope]).toBe("Inspect the tests");
    await stop();
    expect(host.cancel).toHaveBeenCalledExactlyOnceWith(latest?.runId);
  },
);

it.each([
  "history",
  "session",
  "membership",
  "profile",
  "draft",
  "capability",
  "model",
  "project",
  "payload",
  "device",
  "window",
])("rejects a handoff after %s changes during review", async (change) => {
  const { entry, session, open, target: channelTarget } = portable();
  const review = open();
  const [target] = await handoffTargets(review);
  const preview = handoffPreview(review, target, "conversation");
  if (change === "history") entry.messages = [];
  if (change === "session") session.generation++;
  if (change === "membership")
    host.list.mockResolvedValue({ threads: [{ ...thread, members: ["other"] }] });
  if (change === "profile") host.profile = "other";
  if (change === "draft") host.active.threadDrafts[scope] = "replacement";
  if (change === "capability") host.capability = undefined;
  if (change === "model") host.models.mockResolvedValue([]);
  if (change === "project")
    host.channels.mockResolvedValue({
      conversations: [channel, { ...channelTarget, project_id: "another" }],
    });
  if (change === "device") host.device = "remote";
  if (change === "window") host.models.mockResolvedValue([{ id: "one", contextWindow: 8192 }]);
  const next = vi.fn();
  startHandoff(
    review,
    target,
    "conversation",
    16000,
    change === "payload" ? "unreviewed text" : preview.prompt,
    next,
  );
  await vi.waitFor(() =>
    expect(next).toHaveBeenLastCalledWith(expect.objectContaining({ phase: "failed" })),
  );
  expect(host.launch).not.toHaveBeenCalled();
});

async function providers(planning = false, includeFiles = false) {
  const { target } = portable(planning);
  host.agent.project_id = "p";
  host.routing.mockResolvedValue({ devices: [{ id: "local", is_own: true, owner_user_id: "me" }] });
  host.nativeModels.mockResolvedValue([{ id: "one", label: "Shared model name" }]);
  const files = includeFiles
    ? (await prepare("Inspect the tests", planning)).review.input.files
    : [];
  const draft = providerDraft(
    { accountId: "me", place, draft: "Inspect the tests", planning, reply: undefined, files },
    "codex",
  );
  const options = await comparisonOptions(draft);
  expect(options.map((o) => o.id)).toEqual(["one", "one"]);
  const review = selectProviders(draft, options);
  const rows: Record<string, FileReviewState> = {};
  const launch = (targets = review.targets) =>
    startComparisons(
      review,
      checkout,
      targets,
      (choice, next) => {
        rows[choice.engine] = next;
      },
      vi.fn(),
      { review, checkout },
    );
  return { review, draft, options, target, launch, rows };
}

it.each([true, false])(
  "runs reviewed files on one CLI only when its image support matches (%s)",
  async (images) => {
    const { file } = await prepare("Inspect the tests");
    const files = images ? [file] : [{ ...file, mimeType: "image/png" as const }];
    host.images = images;
    const { review, rows: states, start } = comparison(false, files);
    expect(() => startComparisons(review, checkout, review.targets, vi.fn(), vi.fn())).toThrow(
      "Confirm the providers",
    );
    const batch = start();
    await vi.waitFor(() =>
      expect(states.one?.phase, states.one?.error).toBe(images ? "running" : "failed"),
    );
    if (!images) {
      expect(host.launch).not.toHaveBeenCalled();
      expect(host.worktree).not.toHaveBeenCalled();
    } else {
      await vi.waitFor(() => expect(host.launch).toHaveBeenCalledTimes(2));
      for (const [{ body }] of host.launch.mock.calls) {
        expect(body).toMatchObject({
          private_worktree: base,
          private_attachments: true,
          attachment_ids: [file.id],
        });
      }
    }
    await Promise.all(batch.map(({ stop }) => stop()));
  },
);

it("delivers only the reviewed local files to both independent model sessions", async () => {
  const { review, launch, rows } = await providers(false, true);
  const [file] = review.input.files;
  expect(() => startComparisons(review, checkout, review.targets, vi.fn(), vi.fn())).toThrow(
    "Confirm the providers",
  );
  expect(host.worktree).not.toHaveBeenCalled();
  const batch = launch();
  await vi.waitFor(() =>
    expect(
      host.launch,
      JSON.stringify([rows.codex?.error, rows.claude?.error]),
    ).toHaveBeenCalledTimes(2),
  );
  for (const [{ body }] of host.launch.mock.calls) {
    expect(body).toMatchObject({
      private_worktree: base,
      private_attachments: true,
      attachment_ids: [file.id],
      attachments: [
        {
          id: file.id,
          name: "notes.md",
          mime_type: "text/plain",
          data_url: "data:text/plain;base64," + btoa("private contents"),
        },
      ],
      apps_connected: false,
      context: [],
      engine: { fresh: true },
    });
    expect(body.channel_id).toBeUndefined();
    expect(body.space_id).toBeUndefined();
    expect(body.agent_memory).toBeUndefined();
  }
  expect(useMistyDraftAttachments.getState().drafts.t).toEqual([file]);
  await Promise.all(batch.map(({ stop }) => stop()));
});

it("prevents checkout when the local files change after provider consent", async () => {
  const { launch } = await providers(false, true);
  useMistyDraftAttachments.setState({ drafts: {} });
  expect(launch).toThrow("draft changed");
  expect(host.worktree).not.toHaveBeenCalled();
  expect(host.launch).not.toHaveBeenCalled();
});

it("refuses a legacy text-only comparison host before preparing a checkout", async () => {
  const { launch, rows } = await providers(true, true);
  host.comparisonFiles = undefined;
  launch();
  await vi.waitFor(() => expect(rows.codex?.phase).toBe("failed"));
  expect(host.worktree).not.toHaveBeenCalled();
  expect(host.launch).not.toHaveBeenCalled();
});

it.each([true, false])(
  "dispatches matching slugs to their exact private CLIs in separate worktrees with plan=%s",
  async (planning) => {
    const { review, draft, options, rows, launch } = await providers(planning);
    expect(new Set(options.map((option) => option.key)).size).toBe(2);
    expect(modelPickerModelKey("cli", "a:one")).not.toBe(modelPickerModelKey("clia:", "one"));
    expect(() => selectProviders(draft, [options[0], options[0]])).toThrow();
    expect(() => startComparisons(review, checkout, review.targets, vi.fn(), vi.fn())).toThrow(
      "Confirm the providers",
    );
    expect(() =>
      startComparisons(review, checkout, review.targets, vi.fn(), vi.fn(), {
        review,
        checkout: { ...checkout },
      }),
    ).toThrow("Confirm the providers");
    expect(host.worktree).not.toHaveBeenCalled();
    const batch = launch();
    await vi.waitFor(() =>
      expect(
        host.launch,
        JSON.stringify([rows.claude?.error, rows.codex?.error]),
      ).toHaveBeenCalledTimes(2),
    );
    expect(new Set(host.worktree.mock.calls.map(([req]) => req.thread)).size).toBe(2);
    for (const target of review.targets) {
      const body = host.launch.mock.calls.find(
        ([req]) => req.body.conversation_id === target.thread,
      )![0].body;
      const profile = target.engine === "codex" ? host.agent : host.target;
      expect(body).toMatchObject({
        engine: { id: target.engine, model: "one", fresh: true },
        agent: { name: profile.name, instructions: profile.instructions },
        private_worktree: base,
        permission_mode: planning ? "plan" : "supervised",
        collaboration_mode: planning ? "plan" : "act",
        prompt: "Inspect the tests",
        context: [],
        attachments: [],
        apps_connected: false,
      });
      for (const key of [
        "space_id",
        "agent_kit",
        "agent_memory",
        "channel_id",
        "history_turns",
        "browser",
        "computer_use",
        "origin_device_id",
        "hub",
      ])
        expect(body[key]).toBeUndefined();
    }
    await batch.find((item) => item.target.engine === "codex")!.stop();
    expect(host.cancel).toHaveBeenCalledExactlyOnceWith(rows.codex.runId);
    expect(rows.claude.phase).toBe("running");
    expect(host.active.threadDrafts[scope]).toBe("Inspect the tests");
  },
);

it.each([
  "channel",
  "project",
  "native catalog",
  "disabled",
  "permission mode",
  "paired device",
  "host capability",
])("aborts the whole comparison before checkout on changed %s", async (change) => {
  const { target, launch, rows } = await providers();
  if (change === "channel")
    host.channels.mockResolvedValue({
      conversations: [channel, { ...target, audience: "space" }],
    });
  if (change === "project")
    host.channels.mockResolvedValue({
      conversations: [channel, { ...target, project_id: "different" }],
    });
  if (change === "native catalog") host.nativeModels.mockResolvedValue([]);
  if (change === "disabled") host.claudeEnabled = false;
  if (change === "permission mode") host.editsOnly = true;
  if (change === "paired device")
    host.routing.mockResolvedValue({
      devices: [{ id: "paired", is_own: true, owner_user_id: "me" }],
    });
  if (change === "host capability") host.capability = undefined;
  launch();
  await vi.waitFor(() => expect(rows.codex.phase).toBe("failed"));
  expect(rows.claude.phase).toBe("failed");
  expect(host.launch).not.toHaveBeenCalled();
  expect(host.worktree).not.toHaveBeenCalled();
});

it("checks the exact private profile and prompt before consent can be used", async () => {
  const { launch } = await providers();
  host.target.instructions = "Changed";
  expect(() => launch()).toThrow("reviewed private agent");
  const draft = "access_token = sample-only";
  host.active.threadDrafts[scope] = draft;
  expect(() =>
    providerDraft({ accountId: "me", place, draft, planning: false, reply: undefined }, "codex"),
  ).toThrow("credentials");
  expect(host.worktree).not.toHaveBeenCalled();
});

it("rechecks each CLI after its checkout and preserves the peer if one loses eligibility", async () => {
  const { review, launch, rows } = await providers();
  host.worktree.mockImplementation(({ thread }) => {
    host.claudeEnabled = false;
    return { base, folder: "/chats/" + thread };
  });
  launch();
  await vi.waitFor(() => expect(rows.codex.phase).toBe("running"));
  expect(rows.claude.phase).toBe("failed");
  expect(host.launch).toHaveBeenCalledOnce();
  const id = rows.codex.runId;
  host.claudeEnabled = true;
  host.worktree.mockImplementation(({ thread }) => ({ base, folder: "/chats/" + thread }));
  launch(review.targets.filter((target) => target.engine === "claude"));
  await vi.waitFor(() => expect(rows.claude.phase).toBe("running"));
  expect(rows.codex.runId).toBe(id);
  expect(host.launch).toHaveBeenCalledTimes(2);
  expect(host.worktree.mock.calls[0]).toEqual(host.worktree.mock.calls[2]);
});
