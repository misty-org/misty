// T3 Code composerPullRequestMatches.ts and pullRequestComposerTrigger.ts
// (3230a8a3, MIT © 2026 T3 Tools Inc.). Only links already present on the
// user's current branch can be suggested. Never send the draft to a forge.
import { useEffect, useState } from "react";
import { threadPositions } from "@/features/agents/channel-threads/thread_moves";
import { useThreadStore, type ThreadEntry } from "@/features/agents/channel-threads/thread_store";
import type { ThreadPlace } from "@/features/agents/channel-threads/thread_types";
import {
  spaceProjects,
  type SpaceProjectSummary,
} from "@/features/agents/spaces-gateway/spaces_gateway";
import { matchesPromptRepository } from "@/shared/lib/prompt_links";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { isMobileApp } from "@/shared/platform/mobile";
import { containsReviewCredential } from "@/features/agents/conversations/composer/review_credentials";
import { currentReferenceChannel, threadLabel } from "./mention_threads";
import type { Trigger } from "./composer_triggers";

type Query = "project" | "github" | "gitlab";
function queryOf(trigger?: Trigger): Query | undefined {
  if (trigger?.kind === "file" && trigger.query.toLowerCase() === "project") return "project";
  if (trigger?.kind === "pull") return "github";
  if (trigger?.kind === "prompt" && /^\d{1,15}$/.test(trigger.query)) return "gitlab";
}

// Bound the match to complete credential-free URLs from the project repository.
// Ignore query strings, fragments, mirrors, embedded source paths and bundles.
const link =
  /(?:^|[\s(<])https:\/\/(github\.com|gitlab\.com)\/([a-zA-Z0-9._/-]{1,400}?)(\/pull\/|\/-\/merge_requests\/)([1-9]\d{0,14})(?=$|[\s)>])/g;
export function matchLinkedPullRequests(
  project: SpaceProjectSummary,
  entry: ThreadEntry,
  query: string,
  gitlab: boolean,
) {
  const host = gitlab ? "gitlab.com" : "github.com";
  const path = gitlab ? "/-/merge_requests/" : "/pull/";
  const exact = Number(query);
  const links = new Map<
    number,
    { number: number; updatedAt: number; url: string; repository: string }
  >();
  const { unsaid } = threadPositions(entry.messages);
  for (const message of entry.messages) {
    const row = message.row;
    if (row.thread_id !== entry.place.threadId || message.failed || unsaid.has(row.id)) continue;
    const text =
      row.kind === "person"
        ? message.text
        : row.kind === "agent"
          ? message.turn?.message.content
          : undefined;
    if (!text) continue;
    for (const match of text.matchAll(link)) {
      const repository = match[2]!;
      const number = Number(match[4]);
      if (
        match[1] !== host ||
        match[3] !== path ||
        containsReviewCredential(repository) ||
        (number !== exact && !String(number).includes(query))
      )
        continue;
      const url = "https://" + host + "/" + repository;
      if (!matchesPromptRepository({ host, path: repository, url }, project.repository_url))
        continue;
      links.set(number, {
        number,
        updatedAt: Date.parse(row.created_at) || 0,
        url: url + path + number,
        repository,
      });
    }
  }
  return [...links.values()]
    .sort(
      (a, b) =>
        Number(b.number === exact) - Number(a.number === exact) || b.updatedAt - a.updatedAt,
    )
    .slice(0, 5);
}

export function useProjectReferences(trigger?: Trigger, scope?: string, place?: ThreadPlace) {
  const kind = queryOf(trigger);
  const channel = useThreadStore((store) =>
    kind && place?.projectId ? store.channels[place.channelId] : undefined,
  );
  const entry = useThreadStore((store) =>
    kind && place?.projectId ? store.threads[place.threadId] : undefined,
  );
  const [result, setResult] = useState<{
    channel: typeof channel;
    scope: string;
    project?: SpaceProjectSummary;
  }>();
  const eligible = !!(
    kind &&
    scope &&
    place?.projectId &&
    entry?.loaded &&
    !entry.error &&
    channel?.referenceSession &&
    hasTauriInternals() &&
    !isMobileApp() &&
    channel.place.projectId === place.projectId &&
    channel.place.agentId === place.agentId &&
    entry.place.threadId === place.threadId &&
    entry.place.agentId === place.agentId &&
    entry.place.spaceId === place.spaceId &&
    entry.place.channelId === place.channelId &&
    entry.place.projectId === place.projectId &&
    channel.threads.some(
      (row) =>
        row.id === place.threadId &&
        row.space_id === place.spaceId &&
        row.conversation_id === place.channelId &&
        row.open &&
        !row.importing,
    ) &&
    currentReferenceChannel(channel, place, scope)
  );
  const projectId = place?.projectId;
  const spaceId = place?.spaceId;
  useEffect(() => {
    if (!eligible || !scope || !spaceId || !projectId) {
      setResult(undefined);
      return;
    }
    let live = true;
    // One existing authorized metadata list. Never query another Space, the
    // forge, a checkout, a linked thread, or any discussion or attachment.
    void spaceProjects(spaceId)
      .then(({ projects }) => {
        if (!live) return;
        const project = projects.find(
          (row) =>
            row.id === projectId &&
            row.space_id === spaceId &&
            !row.archived_at &&
            (row.role === "admin" || row.role === "member"),
        );
        setResult({ channel, scope, project });
      })
      .catch(() => {
        if (live) setResult({ channel, scope });
      });
    return () => {
      live = false;
    };
  }, [eligible, channel, scope, projectId, spaceId]);
  if (!eligible || !channel || !entry || !place || !scope || !trigger)
    return { pending: false, matches: [] };
  if (result?.channel !== channel || result?.scope !== scope) return { pending: true, matches: [] };
  const project = result.project;
  if (!project) return { pending: false, matches: [] };
  const current = () =>
    currentReferenceChannel(channel, place, scope) &&
    useThreadStore.getState().threads[place.threadId] === entry;
  if (kind === "project") {
    const name = threadLabel(project.name);
    const key = project.key;
    if (
      !name ||
      containsReviewCredential(project.name) ||
      containsReviewCredential(key) ||
      !/^[A-Za-z0-9_-]{1,64}$/.test(key)
    )
      return { pending: false, matches: [] };
    return {
      pending: false,
      matches: [
        {
          key: "project:" + key,
          name,
          description: key,
          icon: "project" as const,
          source: "Project",
          insert: "Project “" + name + "” (" + key + ") ",
          current,
        },
      ],
    };
  }
  const gitlab = kind === "gitlab";
  return {
    pending: false,
    matches: matchLinkedPullRequests(project, entry, trigger.query, gitlab).map((item) => ({
      key: "pull:" + item.url,
      name: (gitlab ? "!" : "#") + item.number,
      description: item.repository,
      icon: "pull" as const,
      source: gitlab ? "Merge request" : "Pull request",
      insert: item.url + " ",
      current,
    })),
  };
}
