// Adapted from T3 Code chatViewSend.ts and useMultipleModelSend.ts
// (3230a8a3, MIT © 2026 T3 Tools Inc.). Each selection gets a stable local
// conversation and retry key. No channel send, agent thread creation or upload.
import { invoke } from "@/native/invoke";
import { isMobileApp } from "@/shared/platform/mobile";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { containsReviewCredential } from "@/features/agents/conversations/composer/review_credentials";
import { verifyLocalAgentTarget } from "@/features/agents/conversations/ask/local_agent_draft";
import { listEngines, listEngineModels } from "@/features/agents/engines/engines_api";
import { spaceProjects } from "@/features/agents/spaces-gateway/spaces_gateway";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { maxMistyDraftAttachments } from "@/features/agents/conversations/composer/misty_image_values";
import { threadPromptLengthError } from "./thread_body";
import {
  capturePrivateDraft,
  runPrivateTurn,
  type FileReviewDraft,
  type FileReviewState,
} from "./private_file_run";

import {
  canReadComparisonFiles,
  modelPickerModelKey,
  namedModel,
  reviewedAgent,
  verifyProviderChoices,
  type ProviderChoice,
} from "./comparison_providers";

interface Selection {
  id: string;
  name: string;
  effort: string;
}
export interface ComparisonTarget extends Selection {
  engine: string;
  key: string;
  thread: string;
  provider?: ProviderChoice;
}
export interface Comparison extends ReturnType<typeof capturePrivateDraft> {
  engine: string;
  targets: ComparisonTarget[];
  crossProvider?: boolean;
  // Single-provider draft mode uses the same native worktree, CLI and
  // permission checks. Its branch may differ from the linked clone's HEAD.
  workspace?: { previousFolder?: string; verifyBranch(): Promise<void> };
}

type ComparisonInput = Omit<FileReviewDraft, "files"> & { files?: FileReviewDraft["files"] };

export function baseDraft(input: ComparisonInput, engine: string) {
  if (!hasTauriInternals() || isMobileApp() || !["codex", "claude"].includes(engine))
    throw new Error("Compare models in a private desktop Claude Code or Codex chat.");
  if (!input.draft.trim() || input.draft.trimStart().startsWith("/") || input.reply)
    throw new Error("Use a plain text prompt without a command or a reply.");
  const length = threadPromptLengthError(input.draft);
  if (length) throw new Error(length);
  const files = [...(input.files ?? [])];
  if (
    files.length > maxMistyDraftAttachments ||
    new Set(files.map((file) => file.id)).size !== files.length ||
    files.some((file) => !file.id.startsWith("attachment_") || file.state !== "ready")
  )
    throw new Error("Wait for the selected files to finish preparing on this computer.");
  const draft = capturePrivateDraft({ ...input, files });
  draft.verify();
  return { ...draft, engine };
}

export function comparisonDraft(
  input: ComparisonInput,
  engine: string,
  models: Selection[],
): Comparison {
  const draft = baseDraft(input, engine);
  if (
    models.length < 2 ||
    new Set(models.map((m) => m.id)).size !== models.length ||
    models.some(({ id }) => !namedModel(id))
  )
    throw new Error("Select at least two distinct, named models.");
  return {
    ...draft,
    targets: models.map((model) => ({
      ...model,
      engine,
      key: modelPickerModelKey(engine, model.id),
      thread: "comparison_" + crypto.randomUUID(),
    })),
  };
}

export function providerDraft(input: ComparisonInput, engine: string): Comparison {
  const draft = baseDraft(input, engine);
  if (containsReviewCredential(draft.prompt))
    throw Error(
      "Remove credentials from the comparison prompt before sharing it with two providers.",
    );
  return { ...draft, targets: [], crossProvider: true };
}

export function selectProviders(draft: Comparison, choices: ProviderChoice[]): Comparison {
  draft.verify();
  if (
    !draft.crossProvider ||
    draft.targets.length ||
    new Set(choices.map((choice) => choice.engine)).size !== 2 ||
    new Set(choices.map((choice) => choice.key)).size !== choices.length ||
    choices.some((choice) => !["codex", "claude"].includes(choice.engine) || !namedModel(choice.id))
  )
    throw Error("Choose at least one named model for each provider.");
  return {
    ...draft,
    targets: choices.map((choice) =>
      Object.freeze({
        engine: choice.engine,
        key: choice.key,
        id: choice.id,
        name: choice.name,
        effort: choice.effort,
        thread: "comparison_" + crypto.randomUUID(),
        provider: Object.freeze({ ...choice, profile: Object.freeze([...choice.profile]) }),
      }),
    ),
  };
}

export type Checkout = { url: string; folder: string; base: string };

async function access(review: Comparison) {
  review.verify();
  const { place } = review.input;
  const { ctx, agent, channel } = await verifyLocalAgentTarget(place);
  review.verify();
  if (agent.engine !== review.engine || (channel.project_id || "") !== place.projectId)
    throw new Error("The private destination changed. Reopen the comparison.");
  return { ctx, agent };
}

export async function comparisonRepository(review: Comparison) {
  await access(review);
  const { place } = review.input;
  if (!place.projectId) return "";
  const { projects } = await spaceProjects(place.spaceId);
  review.verify();
  const project = projects.find(
    (p) =>
      p.space_id === place.spaceId &&
      p.id === place.projectId &&
      !p.archived_at &&
      (p.role === "admin" || p.role === "member"),
  );
  if (!project) throw new Error("This project is no longer available.");
  return project.repository_url ?? "";
}

async function checkoutAt(review: Comparison, url: string, folder: string) {
  review.verify();
  const account = review.input.accountId;
  const check = await invoke<{ git: boolean; clone?: string; problem?: string }>(
    "repository_requirements",
    {
      account,
      url,
      checkRemote: false,
    },
  );
  review.verify();
  if (!check.git || !folder || check.clone !== folder || check.problem)
    throw new Error("The linked repository changed. Locate the local clone again.");
  const [head] = await invoke<{ sha: string }[]>("repo_git_commits", { folder, limit: 1 });
  review.verify();
  if (!head || !/^(?:[a-f0-9]{40}|[a-f0-9]{64})$/.test(head.sha))
    throw new Error("Choose a Git repository with a committed revision.");
  return { url, folder, base: head.sha };
}

export async function selectComparisonClone(review: Comparison, url: string) {
  const expected = await comparisonRepository(review);
  review.verify();
  if (!url || (expected && expected !== url))
    throw new Error("Check the project's repository URL.");
  const selected = await invoke<{ path: string } | null>("repository_pick_clone", {
    account: review.input.accountId,
    url,
  });
  review.verify();
  if (selected) return checkoutAt(review, url, selected.path);
}

export interface ComparisonConsent {
  review: Comparison;
  checkout: Checkout;
}

// Resolve every target before creating any worktrees. A changed catalog
// must never silently substitute the CLI default for one of the picks.
async function prepareComparison(
  review: Comparison,
  checkout: Checkout,
  targets: ComparisonTarget[],
) {
  const { accountId, planning } = review.input;
  const expected = await comparisonRepository(review);
  if (expected && expected !== checkout.url) throw new Error("The project's repository changed.");
  const current = await checkoutAt(review, checkout.url, checkout.folder);
  if (review.workspace) {
    if (!expected || expected !== checkout.url) throw new Error("Check the linked project first.");
    await review.workspace.verifyBranch();
    review.verify();
  } else if (current.base !== checkout.base)
    throw new Error("HEAD changed. Review the new commit before starting.");
  if (review.crossProvider) {
    await verifyProviderChoices(
      review,
      targets.map((target) => target.provider!),
    );
    return { accountId, ...(await access(review)) };
  }
  const [available, channels, models] = await Promise.all([
    listEngines(),
    invoke<{ engine: string; enabled: boolean }[]>("engine_channels_list"),
    listEngineModels(review.engine),
  ]);
  review.verify();
  const cli = available.find(({ id }) => id === review.engine);
  if (!canReadComparisonFiles(review, cli))
    throw new Error(
      "This desktop or CLI cannot compare the selected files. Check for updates and image support.",
    );
  if (!cli?.supportsPrivateWorktrees)
    throw new Error("Update Misty desktop to run isolated model comparisons.");
  if (
    !cli.installed ||
    !channels.some((row) => row.engine === review.engine && row.enabled) ||
    !cli.modes?.some((mode) => mode.kind === (planning ? "plans" : "asks"))
  )
    throw new Error("The selected local CLI or permission mode is unavailable.");
  if (
    targets.some(
      (target) => !review.targets.includes(target) || !models.some((m) => m.id === target.id),
    )
  )
    throw new Error("The model list changed. Select the models again.");
  const { ctx, agent } = await access(review);
  return { accountId, ctx, agent };
}

export function startComparisons(
  review: Comparison,
  checkout: Checkout,
  targets: ComparisonTarget[],
  update: (target: ComparisonTarget, state: FileReviewState) => void,
  ready: (target: ComparisonTarget, folder: string) => void,
  consent?: ComparisonConsent,
) {
  if (
    (review.workspace || review.crossProvider || review.input.files.length) &&
    (consent?.review !== review || consent.checkout !== checkout)
  )
    throw Error("Confirm the providers and reviewed checkout before starting.");
  if (
    !targets.length ||
    (review.workspace &&
      (targets.length !== 1 || review.crossProvider || review.input.files.length)) ||
    new Set(targets.map((target) => target.thread)).size !== targets.length ||
    new Set(targets.map((target) => target.key)).size !== targets.length ||
    targets.some(
      (target) =>
        !review.targets.includes(target) ||
        (review.crossProvider
          ? !target.provider ||
            target.provider.engine !== target.engine ||
            target.provider.id !== target.id ||
            target.provider.key !== target.key ||
            target.provider.effort !== target.effort
          : !!target.provider || target.engine !== review.engine),
    )
  )
    throw new Error("Check the selected models.");
  review.verify();
  for (const target of targets) {
    if (target.provider) reviewedAgent(review, target.provider);
  }
  const prepared = prepareComparison(review, checkout, targets);
  return targets.map((target) => {
    const verifyTarget = () => {
      review.verifyOwner();
      if (target.provider) reviewedAgent(review, target.provider);
    };
    const stop = runPrivateTurn(
      verifyTarget,
      (state) => update(target, state),
      async (verify) => {
        const { accountId, ctx, agent: source } = await prepared;
        const agent = target.provider ? reviewedAgent(review, target.provider) : source;
        const checkLaunch = () => {
          verify();
          review.verify();
          ctx.guard();
          const roster = usePersonalAgentsStore.getState();
          if (
            roster.accountId !== accountId ||
            !roster.agents.includes(source) ||
            !source.enabled ||
            source.engine !== review.engine ||
            source.owner_user_id !== accountId ||
            !roster.agents.includes(agent) ||
            !agent.enabled ||
            agent.owner_user_id !== accountId ||
            agent.engine !== target.engine
          )
            throw new Error("The local agent changed.");
        };
        checkLaunch();
        // Never create, repair, or replace a previous checkout. The native
        // comparison_folder guard validates its record, owner and detached HEAD.
        const previous = review.workspace?.previousFolder;
        const { base, folder } = previous
          ? { base: checkout.base, folder: previous }
          : await invoke<{ base: string; folder: string }>("repository_thread_worktree", {
              account: accountId,
              thread: target.thread,
              url: checkout.url,
              base: checkout.base,
            });
        checkLaunch();
        if (
          base !== checkout.base ||
          !folder ||
          folder === checkout.folder ||
          folder.split(/[\\/]/).pop() !== target.thread
        )
          throw new Error("Misty couldn't verify this model's worktree.");
        if (target.provider) {
          await verifyProviderChoices(review, [target.provider]);
          checkLaunch();
        }
        ready(target, folder);
        const { planning, files } = review.input;
        const ids = files.map((file) => file.id);
        return {
          agentId: agent.id,
          agentDefinition: agent,
          engineId: target.engine,
          modelId: target.id,
          conversationId: target.thread,
          prompt: review.prompt,
          executionMode: "user",
          mode: "drawer",
          surfaceId: "global",
          trigger: "message",
          context: [],
          permissionMode: planning ? "plan" : "supervised",
          collaborationMode: planning ? "plan" : "act",
          ...(files.length
            ? {
                attachmentIds: ids,
                attachmentNames: Object.fromEntries(files.map(({ id, name }) => [id, name])),
              }
            : {}),
          privateWorktreeRun: {
            accountId,
            base,
            effort: target.effort,
            verify: checkLaunch,
            reviewedFileIds: files.length ? [...ids] : undefined,
          },
          idempotencyKey: review.workspace
            ? "local-draft-worktree:" + crypto.randomUUID()
            : "local-model-comparison:" + target.thread,
        };
      },
    );
    return { target, stop };
  });
}
