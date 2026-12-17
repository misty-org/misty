import { useShortcutHandler } from "@/features/shortcuts";
import { useLayoutEffect, useRef, useState } from "react";
import {
  linkedThreadFor,
  linkedThreadFromPath,
  linkedThreadPath,
} from "@/shared/lib/linked_thread_route";
import { agentDraftsPath } from "@/shared/lib/agent_draft_route";
import { Archive, FilePenLine, RefreshCw, SlidersHorizontal } from "lucide-react";
import { Button, ErrorState, IconButton, PaneLoading, Text, notify } from "@misty/ui";
import {
  agentThreadPath,
  useAgentAccountId,
  usePersonalAgentsStore,
  useSpaceAgents,
} from "@/features/agents";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { useLabOptions } from "@/features/settings/lab_options";
import { useSpaceConversationList } from "@/features/spaces/chat/space_conversations_resource";
import { indexThreadProjects } from "./thread_folders";
import { openSettings } from "@/features/settings/open_settings";
import {
  useArchiveActions,
  useArchiveScope,
  usePersonalArchive,
  type ArchiveScope,
} from "./thread_archive";
import { UnifiedThreadsView } from "./UnifiedThreadsView";
import { useHubThreads, type HubThreadRow } from "./hub_live";
import { AgentItems } from "./AgentItems";
import { LinkedThreadPreview } from "./LinkedThreadPreview";
import { currentLinkedOwner, linkedOwner } from "./linked_thread";

// Index and open existing threads only. This surface never submits a prompt,
// starts a CLI session or targets a human conversation.
export function WorkbenchThreadsPage({
  spaceId,
  route,
  onNavigate,
}: {
  spaceId: string;
  route?: string;
  onNavigate?: (route: string) => void;
}) {
  const account = useAgentAccountId();
  const archive = useArchiveScope();
  const owner = archive?.spaceId === spaceId && archive.account === account ? archive : undefined;
  if (!spaceId || !account) return null;
  const index = `/spaces/${encodeURIComponent(spaceId)}/agent-threads`;
  if (route && route !== index) {
    const target = linkedThreadFromPath(spaceId, route);
    const back = () => onNavigate?.(index);
    if (!target || !owner || !onNavigate)
      return (
        <ErrorState
          title="Preview unavailable"
          action={{ label: "Back to threads", onClick: back }}
        />
      );
    return (
      <LinkedThreadPreview
        key={JSON.stringify([owner.key, route])}
        account={account}
        target={target}
        onBack={back}
      />
    );
  }
  return (
    <SpaceThreads
      key={JSON.stringify([account, spaceId, owner?.key])}
      spaceId={spaceId}
      account={account}
      archive={owner}
      onNavigate={onNavigate}
    />
  );
}

function SpaceThreads({
  spaceId,
  account,
  archive,
  onNavigate,
}: {
  spaceId: string;
  account: string;
  archive?: ArchiveScope;
  onNavigate?: (route: string) => void;
}) {
  const {
    threads: all,
    error,
    loading,
    hasMore,
    reload,
    more,
    archiveSupported,
  } = useHubThreads(spaceId, archive && !archive.personal ? false : undefined);
  const local = usePersonalArchive(archive, all);
  const actions = useArchiveActions(archive, archive?.personal ? local.reload : reload);
  const threads = archive?.personal ? all?.filter((row) => !local.isHidden(row)) : all;
  const active = useRef(false);
  useLayoutEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
    };
  }, []);
  async function preview(row: HubThreadRow) {
    const scope = linkedOwner(account, spaceId);
    if (
      !currentLinkedOwner(scope) ||
      (row.space_id && row.space_id !== spaceId) ||
      !threads?.some((item) => item.id === row.id && item.conversation_id === row.conversation_id)
    )
      return;
    try {
      const target = await linkedThreadFor(account, {
        spaceId,
        channelId: row.conversation_id,
        threadId: row.id,
      });
      if (active.current && currentLinkedOwner(scope)) onNavigate?.(linkedThreadPath(target));
    } catch {
      if (active.current && currentLinkedOwner(scope))
        notify({ message: "Couldn’t preview this thread.", tone: "error" });
    }
  }
  // Bind shortcuts to the session that loaded this list, including across refreshes.
  const [keyboardOwner] = useState(() => (archive ? linkedOwner(account, spaceId) : undefined));
  const organizer = useRef<HTMLElement>(null);
  const canUndo = () => {
    const root = organizer.current;
    const focus = document.activeElement;
    if (
      !active.current ||
      !keyboardOwner ||
      !currentLinkedOwner(keyboardOwner) ||
      !root?.isConnected ||
      root.closest("[data-tab-kept],[hidden],[inert],[aria-hidden=true]") ||
      !root.getClientRects().length ||
      document.querySelector(
        "[data-misty-dictating],[role=menu],[role=dialog]:not([data-state=closed]),[role=alertdialog],[data-misty-layer-portal]:not([data-state=closed])",
      )
    )
      return false;
    // Archiving removes the focused row. Body focus is unambiguous only
    // with one mounted visible organizer in this window.
    return focus === document.body
      ? Array.from(document.querySelectorAll<HTMLElement>("[data-agent-thread-organizer]")).filter(
          (element) =>
            element.getClientRects().length &&
            !element.closest("[data-tab-kept],[hidden],[inert],[aria-hidden=true]"),
        ).length === 1
      : root.contains(focus);
  };
  useShortcutHandler(
    "thread.undo",
    ({ event }) => {
      if (
        event.target !== document.activeElement ||
        event.isComposing ||
        event.keyCode === 229 ||
        event.repeat
      )
        return false;
      return actions.undoLatest();
    },
    canUndo,
  );
  const enabled = archive?.personal ? !!local.rows : archiveSupported;
  const labs = useLabOptions();
  const foldersEnabled =
    labs.folders &&
    archive &&
    !archive.personal &&
    currentLinkedOwner(linkedOwner(account, spaceId));
  const channels = useSpaceConversationList(foldersEnabled ? spaceId : "");
  const folders =
    foldersEnabled && channels.data && !channels.error
      ? {
          source: indexThreadProjects(spaceId, channels.data),
          twoLines: labs.twoLines,
        }
      : undefined;
  const profiles = useSpaceAgents(spaceId);
  const owner = usePersonalAgentsStore((state) => state.accountId);
  const agents = new Map((account === owner ? profiles : []).map((agent) => [agent.id, agent]));
  return (
    <main
      ref={organizer}
      data-agent-thread-organizer=""
      aria-label="Agent threads"
      className="@container/threads flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto"
    >
      <div className="mx-auto flex w-full min-w-0 max-w-3xl flex-col gap-3 p-2 @md/threads:gap-4 @md/threads:p-5">
        <div className="flex min-w-0 items-center justify-between gap-2">
          <Text size="page" weight="semibold">
            Agent threads
          </Text>
          <IconButton
            label="Local drafts"
            className="ml-auto"
            onClick={() => requestOpenRoute(agentDraftsPath, true)}
          >
            <FilePenLine />
          </IconButton>
          <IconButton label="Thread settings" onClick={() => openSettings("threads")}>
            <SlidersHorizontal />
          </IconButton>
          {archive && (
            <IconButton label="Archived threads" onClick={() => openSettings("archived")}>
              <Archive />
            </IconButton>
          )}
          <IconButton
            label="Refresh agent threads"
            disabled={loading}
            onClick={() => {
              void reload();
              void local.reload();
            }}
          >
            <RefreshCw />
          </IconButton>
        </div>
        {keyboardOwner && threads && !error && (!archive?.personal || !!local.rows) && (
          <AgentItems
            owner={keyboardOwner}
            onReload={reload}
            threads={threads}
            agentName={(id) => agents.get(id)?.name || "Agent"}
          />
        )}
        {local.error && (
          <ErrorState
            inline
            title={local.error}
            action={{ label: "Retry", onClick: () => void local.reload() }}
          />
        )}
        {error && (
          <ErrorState
            title="Couldn’t load agent threads"
            action={{ label: "Retry", onClick: () => void reload() }}
          />
        )}
        {!threads && !error && <PaneLoading label="Opening agent threads" />}
        {threads && (
          <UnifiedThreadsView
            spaceId={spaceId}
            scopeKey={archive?.key}
            threads={threads}
            allowShortcuts={
              keyboardOwner
                ? (row) =>
                    active.current &&
                    !error &&
                    (!archive?.personal || !!local.rows) &&
                    currentLinkedOwner(keyboardOwner) &&
                    (!row.space_id || row.space_id === spaceId) &&
                    threads.some(
                      (item) => item.id === row.id && item.conversation_id === row.conversation_id,
                    )
                : undefined
            }
            folders={folders}
            agentOf={(id) => (id ? agents.get(id) : undefined)}
            onReload={reload}
            archive={
              archive
                ? {
                    enabled,
                    personal: archive.personal,
                    busy: actions.busy,
                    onArchive: (row) => {
                      if (
                        enabled &&
                        threads.some(
                          (item) =>
                            item.id === row.id && item.conversation_id === row.conversation_id,
                        )
                      )
                        void actions.update(row, true);
                    },
                  }
                : undefined
            }
            onPreviewThread={archive && onNavigate ? (row) => void preview(row) : undefined}
            onOpenThread={(row) => {
              if (
                threads.some(
                  (item) => item.id === row.id && item.conversation_id === row.conversation_id,
                )
              )
                requestOpenRoute(agentThreadPath(spaceId, row.conversation_id, row.id), true);
            }}
          />
        )}
        {hasMore && (
          <Button variant="quiet" disabled={loading} onClick={() => void more()}>
            Load older threads
          </Button>
        )}
      </div>
    </main>
  );
}
