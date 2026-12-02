import { invoke } from "@/native/invoke";
import { spaceRequest } from "@/features/spaces/api/api";
import type { SpaceProject } from "./task_types";

interface RepoPullRequest {
  number: number;
  title: string;
  body: string;
  branch: string;
  author_login: string;
  draft: boolean;
  merged: boolean;
  closed: boolean;
  merged_at: string | null;
  review_requested: boolean;
}

export type GitHubReach = "ok" | "no_gh";

const settleMs = 60_000;
const lastAsked = new Map<string, number>();
const inFlight = new Map<string, Promise<GitHubReach>>();

async function catchUp(spaceId: string, project: SpaceProject): Promise<GitHubReach> {
  if (!project.github_repo) return "ok";
  const pullRequests = await invoke<RepoPullRequest[] | null>("project_repo_pull_requests", {
    repo: project.github_repo,
  });
  if (!pullRequests) return "no_gh";
  if (pullRequests.length) {
    await spaceRequest(
      `/spaces/${encodeURIComponent(spaceId)}/projects/${encodeURIComponent(project.id)}/pull-requests`,
      { method: "POST", body: JSON.stringify({ pull_requests: pullRequests }) },
    );
  }
  return "ok";
}

export function catchUpWithGitHub(
  spaceId: string,
  project: SpaceProject,
  options: { now?: boolean } = {},
): Promise<GitHubReach> {
  const key = `${spaceId}:${project.id}`;
  const running = inFlight.get(key);
  if (running) return running;
  if (!options.now && Date.now() - (lastAsked.get(key) ?? 0) < settleMs)
    return Promise.resolve("ok");
  lastAsked.set(key, Date.now());
  const work = catchUp(spaceId, project).finally(() => inFlight.delete(key));
  inFlight.set(key, work);
  return work;
}
