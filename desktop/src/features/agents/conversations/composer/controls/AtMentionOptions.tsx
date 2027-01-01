import {
  CircleDot,
  GitBranch,
  GitCommitHorizontal,
  GitPullRequest,
  Globe,
  MessageSquare,
  Terminal,
} from "lucide-react";
import type { SuggestionItem } from "@misty-ui/desktop";
import {
  fileReference,
  withFileReference,
  type FileTrigger,
} from "@misty/agent-kit/composer/fileReferences";
import { pageLabel, type useBrowserTabs } from "@features/browser";
import { FileNameIcon } from "@features/files/access";
import type { useSessionRegistry } from "@features/agents/sessions";
import {
  terminalTabTitle,
  type TerminalTab,
} from "@features/agents/context-panel/terminal/terminalStore";
import {
  formatMentionToken,
  matchScore,
  parseCategoryFilter,
  replaceTriggerToken,
  safePublicUrl,
  safeRelativePath,
  type AtMentionArtifact,
  type AtMentionCategory,
  type AtMentionChat,
  type AtMentionReference,
} from "./atMentionReferences";
import type { RepoData } from "./useMentionSources";

type MentionIcon = Parameters<typeof SuggestionItem>[0]["icon"];
export interface MentionOption {
  id: string;
  category: AtMentionCategory;
  reference: AtMentionReference;
  label: string;
  detail: string;
  searchText: string;
  icon: MentionIcon;
  insert: (text: string, trigger: FileTrigger) => { text: string; cursor: number };
}

const FILE_LIMIT = 14,
  CATEGORY_LIMIT = 6,
  TOTAL_LIMIT = 36;
const CATEGORY_ORDER: readonly AtMentionCategory[] = [
  "file",
  "git",
  "forge",
  "chat",
  "terminal",
  "browser",
  "artifact",
];

function makeOption(
  id: string,
  category: AtMentionCategory,
  kind: AtMentionReference["kind"],
  token: string,
  label: string,
  detail: string,
  searchText: string,
  icon: MentionIcon,
  summary: string,
  extra?: { external?: boolean; refLabel?: string; insert?: MentionOption["insert"] },
): MentionOption {
  return {
    id,
    category,
    label,
    detail,
    searchText,
    icon,
    reference: {
      id,
      category,
      kind,
      token,
      label: extra?.refLabel ?? label,
      external: extra?.external,
      summary,
    },
    insert: extra?.insert ?? ((text, trigger) => replaceTriggerToken(text, trigger, token)),
  };
}

type SessionRow = ReturnType<typeof useSessionRegistry.getState>["sessionsById"][string];
type BrowserTab = ReturnType<typeof useBrowserTabs.getState>["tabs"][number];

/** Everything `@` can name from where the person writes. */
export function mentionOptions({
  folder,
  repo,
  threads,
  conversationId,
  sessions,
  terminalTabs,
  browserTabs,
  artifacts,
}: {
  folder: string;
  repo: RepoData;
  threads: readonly AtMentionChat[] | undefined;
  conversationId: string;
  sessions: readonly SessionRow[];
  terminalTabs: readonly TerminalTab[];
  browserTabs: readonly BrowserTab[];
  artifacts: readonly AtMentionArtifact[];
}): MentionOption[] {
  const options: MentionOption[] = [];
  const push = (...args: Parameters<typeof makeOption>) => options.push(makeOption(...args));

  if (folder) {
    for (const entry of repo.files) {
      if (!safeRelativePath(entry.rel)) continue;
      const parts = entry.rel.split("/");
      const base = parts[parts.length - 1] ?? entry.rel;
      const token = fileReference(entry.rel);
      const dir = parts.length > 1 ? parts.slice(0, -1).join("/") : entry.isDir ? "Folder" : "File";
      push(
        `file:${entry.rel}`,
        "file",
        entry.isDir ? "folder" : "file",
        token,
        base,
        dir,
        `${base} ${entry.rel}`,
        <FileNameIcon name={base} kind={entry.isDir ? "folder" : "file"} />,
        `${entry.isDir ? "Folder" : "File"}: ${entry.rel}`,
        {
          refLabel: entry.rel,
          insert: (text, activeTrigger) => {
            const inserted = `${token}${text.slice(activeTrigger.end).startsWith(" ") ? "" : " "}`;
            return {
              text: withFileReference(text, activeTrigger, entry.rel),
              cursor: activeTrigger.start + inserted.length,
            };
          },
        },
      );
    }
    for (const branch of repo.branches?.branches ?? []) {
      const current = branch.name === repo.branches?.current;
      push(
        `branch:${branch.name}`,
        "git",
        "branch",
        formatMentionToken("branch", branch.name),
        branch.name,
        current ? "Current branch" : branch.remote ? "Remote branch" : "Branch",
        `${branch.name} ${branch.localName} branch git`,
        GitBranch,
        `Git branch: ${branch.name}${current ? " (current)" : ""}`,
      );
    }
    for (const commit of repo.commits) {
      const subject = commit.subject.trim() || commit.shortSha;
      push(
        `commit:${commit.sha}`,
        "git",
        "commit",
        formatMentionToken("commit", commit.shortSha),
        subject,
        commit.author ? `Commit ${commit.shortSha}, ${commit.author}` : `Commit ${commit.shortSha}`,
        `${commit.shortSha} ${commit.sha} ${subject} ${commit.author} commit git`,
        GitCommitHorizontal,
        `Git commit ${commit.shortSha}: ${subject}`,
        { refLabel: commit.shortSha },
      );
    }
    for (const pr of repo.prs) {
      const url = safePublicUrl(pr.url);
      push(
        `pr:${pr.number}`,
        "forge",
        "pr",
        `@pr:#${pr.number}`,
        `#${pr.number} ${pr.title}`,
        pr.isDraft ? `Draft PR, ${pr.headRef}` : `PR, ${pr.headRef}`,
        `pr #${pr.number} ${pr.number} ${pr.title} ${pr.headRef} ${pr.author}`,
        GitPullRequest,
        `External PR #${pr.number}: ${pr.title}${url ? ` (${url})` : ""}`,
        { external: true },
      );
    }
    for (const issue of repo.issues) {
      const url = safePublicUrl(issue.url);
      push(
        `issue:${issue.number}`,
        "forge",
        "issue",
        `@issue:#${issue.number}`,
        `#${issue.number} ${issue.title}`,
        issue.author ? `Issue, ${issue.author}` : "Issue",
        `issue #${issue.number} ${issue.number} ${issue.title} ${issue.author}`,
        CircleDot,
        `External Issue #${issue.number}: ${issue.title}${url ? ` (${url})` : ""}`,
        { external: true },
      );
    }
  }

  const chatMap = new Map<string, AtMentionChat>();
  for (const thread of threads ?? [])
    if (thread.id && thread.id !== conversationId) chatMap.set(thread.id, thread);
  for (const session of sessions
    .filter((row) => !row.archived && row.sessionId !== conversationId)
    .sort((a, b) => b.lastActivityAt - a.lastActivityAt)) {
    if (!chatMap.has(session.sessionId)) {
      chatMap.set(session.sessionId, {
        id: session.sessionId,
        title: session.agentName || session.workspaceName || "Chat",
        detail: session.workspaceName ? `Chat, ${session.workspaceName}` : "Chat",
      });
    }
  }
  for (const chat of chatMap.values()) {
    push(
      `chat:${chat.id}`,
      "chat",
      "chat",
      formatMentionToken("chat", chat.title),
      chat.title,
      chat.detail || "Chat",
      `${chat.title} ${chat.detail ?? ""} chat agent thread`,
      MessageSquare,
      `Chat: ${chat.title} (id: ${chat.id})`,
    );
  }

  terminalTabs.forEach((tab, index) => {
    const title = terminalTabTitle(tab, index);
    push(
      `terminal:${tab.id}`,
      "terminal",
      "terminal",
      formatMentionToken("terminal", title),
      title,
      "Terminal",
      `${title} terminal shell`,
      Terminal,
      `Terminal: ${title} (id: ${tab.id})`,
    );
  });

  // Strictly skip private browser tabs and strip query/hash/credentials from URLs (SECURITY.md).
  for (const tab of browserTabs) {
    if (tab.private || !tab.url) continue;
    const publicUrl = safePublicUrl(tab.url);
    if (!publicUrl) continue;
    const label = tab.name || pageLabel(tab.url, tab.title) || publicUrl;
    push(
      `browser:${tab.id}`,
      "browser",
      "browser",
      formatMentionToken("tab", label),
      label,
      "Browser tab",
      `${label} ${publicUrl} tab browser`,
      Globe,
      `External browser tab: ${label} (${publicUrl})`,
      { external: true },
    );
  }

  for (const artifact of artifacts) {
    push(
      `artifact:${artifact.id}`,
      "artifact",
      "artifact",
      formatMentionToken("artifact", artifact.name),
      artifact.name,
      artifact.notebook ? "Library notebook" : "Library artifact",
      `${artifact.name} artifact library`,
      <FileNameIcon name={artifact.name} kind={artifact.notebook ? "folder" : "file"} />,
      `Space Library artifact: ${artifact.name} (id: ${artifact.id}, space: ${artifact.spaceId})`,
    );
  }

  return options;
}

/** The options that match what follows `@`, by kind and best first. */
export function matchingOptions(
  options: readonly MentionOption[],
  rawQuery: string,
): MentionOption[] {
  const { category, query } = parseCategoryFilter(rawQuery);
  const byCategory = new Map<AtMentionCategory, Array<{ option: MentionOption; score: number }>>();
  for (const option of options) {
    if (category && option.category !== category) continue;
    const score = matchScore(option.searchText, option.label, query);
    if (score === null) continue;
    const bucket = byCategory.get(option.category) ?? [];
    bucket.push({ option, score });
    byCategory.set(option.category, bucket);
  }
  const result: MentionOption[] = [];
  for (const cat of CATEGORY_ORDER) {
    const bucket = byCategory.get(cat);
    if (!bucket?.length) continue;
    if (query)
      bucket.sort((a, b) => a.score - b.score || a.option.label.localeCompare(b.option.label));
    const cap = category ? TOTAL_LIMIT : cat === "file" ? FILE_LIMIT : CATEGORY_LIMIT;
    for (const entry of bucket.slice(0, cap)) {
      result.push(entry.option);
      if (result.length >= TOTAL_LIMIT) return result;
    }
  }
  return result;
}
