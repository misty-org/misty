import {
  detectFileTrigger,
  withFileReference,
  type FileTrigger,
} from "@misty/agent-kit/composer/fileReferences";
import {
  applySlashSelection,
  buildSlashMenuItems,
  detectSlashTrigger,
  typedCommands,
} from "@misty/agent-kit/composer/slashCommands";
import { WORKFLOW_BUILT_IN_SLASH_COMMANDS } from "@misty/agent-kit/composer/workflowSkills";
import { askApp, type WorkspaceFile } from "@misty/agent-kit/host/appRequests";
import { FileKindMark, Icon, type Suggestion } from "@misty-ui/mobile";
import {
  Folder,
  FolderGit2,
  GitBranch,
  MessageSquare,
  ScrollText,
  SquareSlash,
} from "lucide-react-native";
import { useEffect, useMemo, useState } from "react";
import { kindOf } from "@/features/library/kinds";
import { useAgents, useCommands } from "@/state/agentStore";
import { isBotThread, useStore } from "@/state/store";
import { useThreads } from "@/state/threadStore";
import type { Computer } from "@/state/types";

/** How many are drawn. Typing one more letter finds the rest. */
const mostShown = 40;
const typingPause = 150;

type MobileMentionKind = "file" | "branch" | "chat" | "workspace";

const prefixKinds: Record<string, MobileMentionKind> = {
  file: "file",
  files: "file",
  folder: "file",
  branch: "branch",
  branches: "branch",
  git: "branch",
  chat: "chat",
  chats: "chat",
  thread: "chat",
  workspace: "workspace",
  workspaces: "workspace",
};

function parseMentionQuery(raw: string): { kind: MobileMentionKind | null; query: string } {
  const colon = raw.indexOf(":");
  if (colon > 0) {
    const kind = prefixKinds[raw.slice(0, colon).toLowerCase()];
    if (kind) return { kind, query: raw.slice(colon + 1).trim() };
  }
  return { kind: null, query: raw.trim() };
}

function formatMentionToken(prefix: string, label: string): string {
  const clean = label
    .replace(/[\r\n"]+/g, " ")
    .trim()
    .slice(0, 100);
  if (!clean) return `@${prefix}`;
  return /^[A-Za-z0-9._#/-]+$/.test(clean) ? `@${prefix}:${clean}` : `@${prefix}:"${clean}"`;
}

function withToken(text: string, { start, end }: FileTrigger, token: string): string {
  const after = text.slice(end);
  return `${text.slice(0, start)}${token}${after.startsWith(" ") ? "" : " "}${after}`;
}

/** What could finish the command, skill, file, branch, chat or workspace being typed at the caret. */
export function useSuggestions(input: {
  computer?: Computer;
  engine: string;
  workspaceId: string;
  bot?: boolean;
  text: string;
  caret: number;
  write: (text: string) => void;
}) {
  const { computer, engine, workspaceId, bot, text, caret, write } = input;
  const computerId = computer?.id ?? "";
  const slash = detectSlashTrigger(text, caret);
  const mention = slash ? null : detectFileTrigger(text, caret);
  const commands = useCommands(computerId, engine, workspaceId);
  const conversations = useStore((state) => state.conversations);
  const workspaces = useStore((state) => state.workspaces);
  const threads = useThreads((state) => state.byWorkspace[workspaceId]?.threads);
  const [found, setFound] = useState<{ query: string; files: WorkspaceFile[]; problem?: string }>();
  const asksCommands = Boolean(slash && computer?.online);
  useEffect(() => {
    if (asksCommands) void useAgents.getState().loadCommands(computerId, engine, workspaceId);
  }, [asksCommands, computerId, engine, workspaceId]);

  const parsedMention = useMemo(
    () => (mention ? parseMentionQuery(mention.query) : null),
    [mention],
  );
  const wantsFiles = Boolean(mention && (!parsedMention?.kind || parsedMention.kind === "file"));
  const fileQuery = wantsFiles && computer?.online ? (parsedMention?.query ?? "") : undefined;
  useEffect(() => {
    if (fileQuery === undefined) return;
    let current = true;
    const timer = setTimeout(() => {
      askApp(computerId, "workspace.files.find", { workspace: workspaceId, query: fileQuery }).then(
        ({ files }) => current && setFound({ query: fileQuery, files }),
        (reason: Error) =>
          current && setFound({ query: fileQuery, files: [], problem: reason.message }),
      );
    }, typingPause);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [computerId, fileQuery, workspaceId]);

  const none = { items: [] as Suggestion[], onPick: () => {} };
  const away = `${computer?.name ?? "The computer"} is asleep or offline, so`;
  if (slash) {
    if (bot) return none;
    // Hide desktop-only `/btw` and `/side` built-ins until mobile has a side-question handler;
    // offer Misty's own commands and workflow skills alongside provider commands and skills.
    const items = buildSlashMenuItems({
      trigger: slash,
      provider: engine,
      catalog: commands?.value ?? { commands: [], skills: [] },
      builtIn: [
        ...typedCommands(commands?.value?.misty ?? []),
        ...WORKFLOW_BUILT_IN_SLASH_COMMANDS,
      ],
      includeMistyBuiltIns: false,
      includeCommandsWithDollar: true,
    }).slice(0, mostShown);
    if (!items.length && commands?.value) return none;
    return {
      items: items.map(({ id, type, label, description }) => ({
        id,
        label,
        line: description,
        mark: <Icon icon={type === "skill" ? ScrollText : SquareSlash} color="cream-muted" />,
      })),
      loading: !commands?.value && commands?.loading ? "Looking for commands" : undefined,
      note: !computer?.online ? `${away} its commands can’t be read.` : commands?.problem,
      onPick: (id: string) => {
        const item = items.find((each) => each.id === id);
        if (!item || item.disabled) return;
        if (item.type !== "slash-command" || item.insert) {
          write(applySlashSelection(text, slash, item).text);
        } else {
          item.run?.();
        }
      },
    };
  }
  if (mention && parsedMention) {
    const filter = parsedMention.query.toLowerCase();
    const only = parsedMention.kind;
    const entries: Array<{ item: Suggestion; apply: () => void }> = [];

    if (!only || only === "file") {
      const files = computer?.online ? (found?.files ?? []).slice(0, 20) : [];
      for (const { path, isDir } of files) {
        const name = path.split("/").at(-1) ?? path;
        entries.push({
          item: {
            id: `file:${path}`,
            label: name,
            line: path === name ? undefined : path,
            mark: isDir ? (
              <Icon icon={Folder} size="detail" color="cream-muted" />
            ) : (
              <FileKindMark bare kind={kindOf(name)} />
            ),
          },
          apply: () => write(withFileReference(text, mention, path)),
        });
      }
    }

    if (!only || only === "branch") {
      const seenBranches = new Set<string>();
      for (const thread of threads ?? []) {
        const branch = thread.gitBranch?.trim();
        if (branch) seenBranches.add(branch);
      }
      for (const conversation of conversations) {
        if (conversation.workspace_id === workspaceId && conversation.branch?.trim()) {
          seenBranches.add(conversation.branch.trim());
        }
      }
      for (const branch of seenBranches) {
        if (filter && !branch.toLowerCase().includes(filter)) continue;
        entries.push({
          item: {
            id: `branch:${branch}`,
            label: branch,
            line: "Branch",
            mark: <Icon icon={GitBranch} size="detail" color="cream-muted" />,
          },
          apply: () => write(withToken(text, mention, formatMentionToken("branch", branch))),
        });
      }
    }

    if (!only || only === "chat") {
      for (const conversation of conversations) {
        if (conversation.archived_at || isBotThread(conversation)) continue;
        const title = conversation.title?.trim() || "Untitled chat";
        if (filter && !title.toLowerCase().includes(filter)) continue;
        entries.push({
          item: {
            id: `chat:${conversation.id}`,
            label: title,
            line: conversation.branch ? `Chat, ${conversation.branch}` : "Chat",
            mark: <Icon icon={MessageSquare} size="detail" color="cream-muted" />,
          },
          apply: () => write(withToken(text, mention, formatMentionToken("chat", title))),
        });
      }
    }

    if (!only || only === "workspace") {
      for (const workspace of workspaces) {
        if (filter && !workspace.name.toLowerCase().includes(filter)) continue;
        entries.push({
          item: {
            id: `workspace:${workspace.id}`,
            label: workspace.name,
            line: "Workspace",
            mark: <Icon icon={FolderGit2} size="detail" color="cream-muted" />,
          },
          apply: () =>
            write(withToken(text, mention, formatMentionToken("workspace", workspace.name))),
        });
      }
    }

    const shown = entries.slice(0, mostShown);
    const waiting = Boolean(fileQuery !== undefined && found?.query !== fileQuery);
    const note =
      !computer?.online && !shown.length
        ? `${away} its files can’t be listed.`
        : (found?.problem ?? (shown.length ? undefined : "No matches"));

    return {
      items: shown.map((entry) => entry.item),
      loading: waiting && !shown.length ? "Looking for files" : undefined,
      note,
      onPick: (id: string) => {
        shown.find((entry) => entry.item.id === id)?.apply();
      },
    };
  }
  return none;
}
