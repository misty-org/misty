// T3 Code BranchToolbar.logic.ts and BranchToolbar.tsx (3230a8a3, MIT
// © 2026 T3 Tools Inc.). A previous seed is local to this private draft.
// Keep only its checkout coordinates, never the prompt, answer, or CLI session.
import type { GitBranchCatalog } from "@misty/ui";
import { readAPISessionGeneration } from "@/api/client/session";
import { currentProfile, currentWindowId } from "@/features/app-windows";
import { invoke } from "@/native/invoke";
import { containsReviewCredential } from "@/features/agents/conversations/composer/review_credentials";
import { useChannelDevicesStore } from "./channel_hosting";
import { namedModel, modelPickerModelKey } from "./comparison_providers";
import {
  baseDraft,
  comparisonRepository,
  selectComparisonClone,
  startComparisons,
  type Checkout,
  type Comparison,
} from "./model_comparison";
import type { FileReviewState } from "./private_file_run";

type Base = { value: string; label: string; sha: string };
type Seed = { checkout: Checkout; branch: Base; thread: string; folder: string };
export interface DraftWorkspace {
  review: Comparison;
  owner: string;
}
export interface WorkspaceChoices {
  workspace: DraftWorkspace;
  folder: string;
  url: string;
  branches: Base[];
  previous?: Seed;
}
const latest = new Map<string, Seed>();
const active = new Set<string>();
const validSha = (sha: string) => /^(?:[0-9a-f]{40}|[0-9a-f]{64})$/.test(sha);
const mismatch = "The checkout changed. Reopen the workspace picker and review it again.";

export function draftWorkspace(
  input: Omit<Parameters<typeof baseDraft>[0], "files">,
  engine: string,
): DraftWorkspace {
  if (!input.place.projectId || !input.place.threadId || containsReviewCredential(input.draft))
    throw Error("Use a private project draft without credentials.");
  const local = () => useChannelDevicesStore.getState().localDeviceId;
  const device = local();
  if (!device) throw Error("Connect this desktop before choosing a workspace.");
  const draft = baseDraft(input, engine);
  const { accountId, place } = input;
  const owner = JSON.stringify([
    accountId,
    readAPISessionGeneration(),
    currentProfile().id,
    currentWindowId(),
    device,
    place.spaceId,
    place.projectId,
    place.channelId,
    place.threadId,
    place.agentId,
    engine,
  ]);
  const check = () => {
    draft.verifyOwner();
    if (device !== local()) throw Error("Return to the original desktop.");
  };
  return {
    owner,
    review: {
      ...draft,
      targets: [],
      verifyOwner: check,
      verify() {
        check();
        draft.verify();
      },
    },
  };
}

async function catalog(review: Comparison, folder: string) {
  review.verify();
  const refs = await invoke<GitBranchCatalog>("repo_git_branches", {
    account: review.input.accountId,
    folder,
  }).catch(() => {
    throw Error("Link this same local checkout as a Workbench project folder first.");
  });
  review.verify();
  if (!validSha(refs.head)) throw Error("Choose a checkout with at least one commit.");
  const rows: Base[] = [
    {
      value: "head",
      label: refs.current ? "Current checkout (" + refs.current + ")" : "Current checkout",
      sha: refs.head,
    },
  ];
  for (const branch of refs.branches) {
    if (!branch.name || !validSha(branch.oid)) continue;
    const kind = branch.remote ? "remote" : "local";
    rows.push({
      value: kind + "/" + branch.name,
      label: branch.name + (branch.remote ? " (remote)" : " (local)"),
      sha: branch.oid,
    });
  }
  return rows;
}

export class MissingWorkspaceClone extends Error {}

export async function workspaceChoices(
  workspace: DraftWorkspace,
  locate = false,
): Promise<WorkspaceChoices> {
  const { review, owner } = workspace;
  const url = await comparisonRepository(review);
  if (!url) throw Error("Link a Git repository to this project first.");
  const account = review.input.accountId;
  if (locate) {
    const selected = await selectComparisonClone(review, url);
    if (!selected) throw new MissingWorkspaceClone("Choose the linked project’s local clone.");
    review.verify();
  }
  const state = await invoke<{ git: boolean; clone?: string; problem?: string }>(
    "repository_requirements",
    { account, url, checkRemote: false },
  );
  review.verify();
  const folder = state.clone;
  if (!state.git)
    throw Error("Check that Git is installed and the project has a valid repository URL.");
  if (!folder || state.problem)
    throw new MissingWorkspaceClone("Locate the project's local Git clone on this desktop first.");
  const branches = await catalog(review, folder);
  const last = latest.get(owner);
  const previous = last?.checkout.folder === folder && last.checkout.url === url ? last : undefined;
  return { workspace, folder, url, branches, previous };
}

export function runDraftWorkspace(
  options: WorkspaceChoices,
  choice: {
    branch: string;
    previous: boolean;
    model: { id: string; name: string; effort: string };
  },
  update: (state: FileReviewState) => void,
  ready: (folder: string, thread: string) => void,
) {
  const { workspace, folder, url } = options;
  const { owner, review } = workspace;
  const prior = choice.previous ? options.previous : undefined;
  const branch = choice.previous
    ? prior?.branch
    : options.branches.find((row) => row.value === choice.branch);
  const { id, name, effort } = choice.model;
  const engine = review.engine;
  review.verify();
  if (!branch || !validSha(branch.sha) || !namedModel(id) || active.has(owner))
    throw Error("Choose an available workspace, branch and named model.");
  const checkout = { base: branch.sha, folder, url };
  const target = {
    engine,
    id,
    name,
    effort,
    key: modelPickerModelKey(engine, id),
    thread: prior?.thread ?? "comparison_" + crypto.randomUUID(),
  };
  const verifyBranch = async () => {
    const branches = await catalog(review, folder);
    if (prior) {
      if (
        prior !== latest.get(owner) ||
        prior.checkout.url !== url ||
        prior.checkout.folder !== folder ||
        prior.checkout.base !== checkout.base
      )
        throw Error(mismatch);
    } else if (
      !branches.some(
        (row) =>
          row.value === branch.value && row.label === branch.label && row.sha === checkout.base,
      )
    )
      throw Error(mismatch);
  };
  const selected: Comparison = {
    ...review,
    targets: [target],
    workspace: { previousFolder: prior?.folder, verifyBranch },
  };
  let path = "";
  active.add(owner);
  try {
    const [{ stop }] = startComparisons(
      selected,
      checkout,
      [target],
      (_, state) => {
        if (state.phase === "running" && path) {
          latest.delete(owner);
          latest.set(owner, { checkout, branch, thread: target.thread, folder: path });
          if (latest.size > 64) latest.delete(latest.keys().next().value!);
        }
        if (state.phase !== "running" && state.phase !== "preparing") active.delete(owner);
        update(state);
      },
      (_, checked) => {
        path = checked;
        ready(checked, target.thread);
      },
      { review: selected, checkout },
    );
    return stop;
  } catch (reason) {
    active.delete(owner);
    throw reason;
  }
}
