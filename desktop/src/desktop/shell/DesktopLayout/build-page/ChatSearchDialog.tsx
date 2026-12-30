import { useEffect, useState } from "react";
import { create } from "zustand";
import { Calendar, Folder, MessageSquare, Search } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import {
  ActionBar,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  EmptyState,
  PaneLoading,
  Pressable,
  RowGroup,
  RowItem,
  SearchField,
  Text,
} from "@misty/ui";
import { showBuddyChat } from "@/features/buddy";
import { parseBotWorkspaceId, useBotsStore, useSessionRegistry } from "@/features/sessions";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { botsPath, useBotChats } from "@/desktop/shell/DesktopLayout/bots/bot_chats";
import { useBuddyPanel } from "@/desktop/shell/DesktopLayout/page-agents/buddy_panel_store";
import { openPageAgentChat } from "@/desktop/shell/DesktopLayout/page-agents/page_agents_store";
import {
  agentsPageOf,
  isBuddyWorkspace,
} from "@/desktop/shell/DesktopLayout/page-agents/page_workspace";
import { globalPagePath } from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import { filterMenuItem } from "./FilterMenuItem";
import { buildThreadPath, getBuildThread } from "./build_threads";
import { useRepositoryRegistry } from "./repository_registry";
import { engineIcon } from "./workspaces/WorkspaceEngineIcon";
import { workspaceThreadPath } from "./workspaces/workspace_thread";

interface ChatSearchHit {
  conversationId: string;
  workspaceId: string;
  engineId: string;
  title: string;
  folder: string;
  turnId: string;
  startedAt: number;
  role: string;
  snippet: string;
}

type DateWindow = "all" | "today" | "week" | "month";

const dateWindows: ReadonlyArray<{ value: DateWindow; label: string }> = [
  { value: "all", label: "Any time" },
  { value: "today", label: "Today" },
  { value: "week", label: "Last 7 days" },
  { value: "month", label: "Last 30 days" },
];

const useChatSearchStore = create<{
  open: boolean;
  initialQuery: string;
  openDialog(initialQuery?: string): void;
  close(): void;
}>((set) => ({
  open: false,
  initialQuery: "",
  openDialog: (initialQuery = "") => set({ open: true, initialQuery }),
  close: () => set({ open: false }),
}));

export function openChatSearchDialog(initialQuery = "") {
  useChatSearchStore.getState().openDialog(initialQuery);
}

function sinceFor(window: DateWindow): number | null {
  const now = Date.now();
  if (window === "today") return now - 86_400_000;
  if (window === "week") return now - 7 * 86_400_000;
  if (window === "month") return now - 30 * 86_400_000;
  return null;
}

function openSearchHit(hit: ChatSearchHit, account: string, scope: string) {
  const registrySession = useSessionRegistry.getState().sessionsById[hit.conversationId];
  const workspaceId = hit.workspaceId || registrySession?.workspaceId || "";

  // 1. Bot chats (bot:* workspace/conversation IDs, matching bot session, or bot conversation record).
  const botChat = useBotChats.getState().chats.find((chat) => chat.id === hit.conversationId);
  if (botChat) {
    const isGroup = Boolean(botChat.group_id);
    requestOpenRoute(
      botsPath({
        bot: botChat.bot_id,
        ...(isGroup ? { chat: botChat.id } : {}),
      }),
    );
    return;
  }
  const directBotId =
    parseBotWorkspaceId(workspaceId) ??
    parseBotWorkspaceId(hit.conversationId) ??
    (workspaceId.startsWith("bot:") ? workspaceId.slice(4) : undefined) ??
    (hit.conversationId.startsWith("bot:") ? hit.conversationId.slice(4) : undefined);
  if (directBotId) {
    requestOpenRoute(botsPath({ bot: directBotId }));
    return;
  }
  const botsById = useBotsStore.getState().botsById;
  if (botsById[workspaceId]) {
    requestOpenRoute(botsPath({ bot: workspaceId }));
    return;
  }
  if (botsById[hit.conversationId]) {
    requestOpenRoute(botsPath({ bot: hit.conversationId }));
    return;
  }

  // 2. Buddy's chats and those beside Browser and Files.
  if (isBuddyWorkspace(workspaceId) || isBuddyWorkspace(hit.conversationId)) {
    showBuddyChat({
      account,
      id: hit.conversationId,
      engine: registrySession?.provider || hit.engineId,
    });
    useBuddyPanel.getState().setOpen(true);
    return;
  }
  const agentsPage = agentsPageOf(workspaceId) ?? agentsPageOf(hit.conversationId);
  if (agentsPage) {
    if (account) openPageAgentChat(agentsPage, account, hit.conversationId);
    requestOpenRoute(globalPagePath(agentsPage));
    return;
  }

  // 3. Build threads take priority when registered in the current Build threads store.
  if (getBuildThread(scope, hit.conversationId)) {
    requestOpenRoute(buildThreadPath(hit.conversationId));
    return;
  }

  // 4. The chat of a workspace becomes a thread of its folder.
  const route =
    workspaceId && workspaceId !== hit.conversationId
      ? workspaceThreadPath(scope, workspaceId, {
          id: hit.conversationId,
          title: hit.title || registrySession?.agentName,
          engine: hit.engineId || registrySession?.provider,
        })
      : undefined;
  if (route) {
    requestOpenRoute(route);
    return;
  }

  // 5. Fallback: Build thread route.
  requestOpenRoute(buildThreadPath(hit.conversationId));
}

export function ChatSearchDialog({ account, scope }: { account: string; scope: string }) {
  const open = useChatSearchStore((state) => state.open);
  const initialQuery = useChatSearchStore((state) => state.initialQuery);
  const close = useChatSearchStore((state) => state.close);
  const repos = useRepositoryRegistry(scope);

  const [query, setQuery] = useState(initialQuery);
  const [folderPrefix, setFolderPrefix] = useState("");
  const [dateWindow, setDateWindow] = useState<DateWindow>("all");
  const [hits, setHits] = useState<ChatSearchHit[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (open && initialQuery) setQuery(initialQuery);
  }, [initialQuery, open]);

  useEffect(() => {
    if (!open || !account) return;
    const trimmed = query.trim();
    if (!trimmed) {
      setHits([]);
      setError("");
      return;
    }
    let live = true;
    const timer = window.setTimeout(() => {
      setLoading(true);
      setError("");
      void invoke<ChatSearchHit[]>("conversation_turns_search", {
        account,
        query: trimmed,
        folderPrefix: folderPrefix || null,
        engineId: null,
        sinceMs: sinceFor(dateWindow),
        untilMs: null,
        limit: 60,
      }).then(
        (found) => {
          if (live) {
            setHits(found);
            setLoading(false);
          }
        },
        (cause: unknown) => {
          if (live) {
            setError(
              cause instanceof Error && cause.message ? cause.message : "Could not search chats.",
            );
            setLoading(false);
          }
        },
      );
    }, 180);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [account, dateWindow, folderPrefix, open, query]);

  return (
    <Dialog open={open} onOpenChange={(next) => !next && close()}>
      <DialogContent className="max-w-3xl">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <Search />
            Search all chats
          </DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <div className="flex min-w-0 items-center gap-1.5">
            <SearchField
              wide
              autoFocus
              aria-label="Search message text across all chats"
              placeholder="Search prompts, replies, errors, file paths…"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onClear={() => setQuery("")}
              containerClassName="min-w-52 flex-1"
            />
            <ActionBar
              label="Filters"
              width="content"
              items={[
                filterMenuItem({
                  id: "folder",
                  icon: Folder,
                  label: "Scope folder",
                  value: folderPrefix,
                  options: [
                    { value: "", label: "All folders" },
                    ...repos.map((repo) => ({ value: repo.path, label: repo.name })),
                  ],
                  priority: 2,
                  onChange: setFolderPrefix,
                }),
                filterMenuItem<DateWindow>({
                  id: "date",
                  icon: Calendar,
                  label: "Date filter",
                  value: dateWindow,
                  options: dateWindows,
                  priority: 1,
                  onChange: setDateWindow,
                }),
              ]}
            />
          </div>

          {error ? (
            <Text size="meta" tone="danger" wrap>
              {error}
            </Text>
          ) : null}

          {loading ? (
            <PaneLoading inline label="Searching chats" />
          ) : !query.trim() ? (
            <EmptyState
              inline
              title="Search across every agent chat"
              line="Type a word or phrase to search saved prompts and replies across all Build threads."
            />
          ) : hits.length === 0 ? (
            <EmptyState
              inline
              title="No matching messages"
              line="Try another search term or wider date range."
            />
          ) : (
            <div className="misty-scrollbar max-h-[55vh] overflow-y-auto">
              <RowGroup>
                {hits.map((hit) => (
                  <SearchHitRow
                    key={`${hit.conversationId}:${hit.turnId}`}
                    hit={hit}
                    onOpen={() => {
                      openSearchHit(hit, account, scope);
                      close();
                    }}
                  />
                ))}
              </RowGroup>
            </div>
          )}
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}

function SearchHitRow({ hit, onOpen }: { hit: ChatSearchHit; onOpen(): void }) {
  const folder = hit.folder.split(/[\\/]/).filter(Boolean).pop();
  return (
    <RowItem multiline hover="row">
      <Pressable
        className="flex min-w-0 flex-1 items-start gap-2.5 after:absolute after:inset-0 after:content-['']"
        onClick={onOpen}
      >
        <span className="mt-0.5 flex shrink-0 items-center">
          {hit.engineId ? engineIcon(hit.engineId) : <MessageSquare />}
        </span>
        <span className="min-w-0 flex-1">
          <span className="flex items-center justify-between gap-2">
            <Text size="meta" weight="medium">
              {hit.title || "Untitled chat"}
            </Text>
            <Text size="caption" tone="muted" className="shrink-0">
              {hit.startedAt ? new Date(hit.startedAt).toLocaleDateString() : ""}
            </Text>
          </span>
          <Text size="caption" tone="muted" lines={2} className="pt-0.5">
            {hit.snippet}
          </Text>
          {hit.folder ? (
            <Text size="micro" tone="muted" className="pt-0.5">
              {`${folder}, ${hit.role}`}
            </Text>
          ) : null}
        </span>
      </Pressable>
    </RowItem>
  );
}
