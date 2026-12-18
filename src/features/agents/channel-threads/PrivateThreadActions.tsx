// T3 Code chatRouteCommands.ts and useThreadLifecycle.tsx at 3230a8a3.
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import { useLayoutEffect, useRef, useState, type RefObject } from "react";
import { useFavoriteEditor } from "@/features/agents/context-panel/editor/FavoriteEditor";
import {
  SquareArrowOutUpRight,
  FilePenLine,
  FolderInput,
  FolderPlus,
  FolderOpen,
  TextCursorInput,
} from "lucide-react";
import {
  PrivateThreadDialog,
  ThreadWorkspaceDialog,
  ThreadProjectDialog,
  notify,
  type ActionBarItem,
} from "@misty/ui";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { onSpaceWindowSwitch, useWorkspaceViewShown } from "@/features/app-windows";
import { useShortcutHandler, useShortcutLabel } from "@/features/shortcuts";
import { panelIdentity, panelThread } from "@/features/agents/context-panel/panes/panel_thread";
import { ENGINE_NAMES, OFFERED_ENGINES } from "@/features/engine-config/channels";
import type { AgentProfile } from "@/shared/schemas";
import { supportsFileReview } from "./attachment_access";
import { bindThreadWorktree } from "./thread_orchestration";
import {
  editorCheckout,
  checkedTitle,
  placeLocalThread,
  titleReview,
} from "./private_thread_actions";
import type { ThreadPlace } from "./thread_types";
import {
  movableThread,
  reviewThreadWorkspace,
  openPromotedProject,
  workspaceTurnIdle,
} from "./thread_workspace";
import { loadChannel } from "./thread_store";

type Review = {
  scope: string;
  agent: AgentProfile;
  title?: ReturnType<typeof titleReview>;
  placeDraft?(text: string): Promise<void>;
};

export function usePrivateThreadActions({
  account,
  place,
  agent,
  root,
  enabled,
  workspaceDevice,
  workspaceIdle,
  project,
}: {
  account: string;
  place?: ThreadPlace;
  agent?: AgentProfile;
  root: RefObject<HTMLElement | null>;
  enabled: boolean;
  workspaceDevice?: string;
  workspaceIdle?: boolean;
  project: string;
}) {
  const shown = useWorkspaceViewShown();
  const identity = enabled ? panelIdentity() : "";
  const scope =
    enabled && shown && place && agent && account
      ? JSON.stringify([identity, account, place, agent.id, agent.engine, project])
      : "";
  const target =
    scope && place ? { origin: place, account, single: true, writable: true } : undefined;
  const source = target && panelThread(target, target.origin.threadId, identity);
  const [review, setReview] = useState<Review>();
  const [workspace, setWorkspace] = useState<{
    scope: string;
    promotion: boolean;
    read: ReturnType<typeof reviewThreadWorkspace>;
  }>();
  const [title, setTitle] = useState<string>();
  const [draft, setDraft] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const active = useRef<string>("");
  const lock = useRef<symbol | undefined>(undefined);
  const cancel = useRef<(() => Promise<void>) | undefined>(undefined);
  const localKey = useShortcutLabel("chat.newLocal");
  const titleKey = useShortcutLabel("thread.regenerateTitle");
  useLayoutEffect(() => {
    active.current = scope;
    setReview(undefined);
    setBusy(false);
    setDraft("");
    setError("");
    setTitle(undefined);
    return () => {
      active.current = "";
      lock.current = undefined;
      void cancel.current?.();
      cancel.current = undefined;
    };
  }, [scope, agent]);
  const current = () =>
    target &&
    active.current === scope &&
    root.current?.isConnected &&
    !root.current.closest("[data-tab-kept],[hidden]") &&
    document.visibilityState !== "hidden"
      ? panelThread(target, target.origin.threadId, identity)
      : undefined;
  const focused = () => {
    const element = document.activeElement;
    return !!(
      element &&
      current() &&
      root.current?.contains(element) &&
      !element.closest(
        ".xterm,.cm-editor,[data-terminal-pane],[data-herdr-stage],[data-private-editor],[data-browser-shortcuts],[hidden],[inert],[aria-hidden=true]",
      ) &&
      !document.querySelector(
        "[role=dialog]:not([data-state=closed]),[role=menu],[role=alertdialog],[data-misty-layer-portal]:not([data-state=closed]),[data-misty-dictating]",
      )
    );
  };
  const engine = OFFERED_ENGINES.find((name) => name === agent?.engine);
  const eligible = !!(
    source &&
    source.maker_user_id === account &&
    !source.importing &&
    !source.imported &&
    engine &&
    agent?.enabled &&
    agent.owner_user_id === account &&
    agent.space_id === place?.spaceId
  );
  const localReady = eligible && !!place?.projectId;
  const canMove = eligible && source && workspaceDevice && movableThread(source, account);
  const workspaceScope =
    canMove && workspaceIdle && workspaceTurnIdle(source)
      ? JSON.stringify([scope, workspaceDevice, source.last_seq, source.session_version])
      : "";
  useLayoutEffect(() => {
    setWorkspace(undefined);
  }, [workspaceScope, agent]);
  useLayoutEffect(() => {
    if (!workspace) return;
    const close = () => setWorkspace((active) => (active === workspace ? undefined : active));
    const stop = onSpaceWindowSwitch(close);
    window.addEventListener(apiSessionInvalidEvent, close);
    return () => {
      stop();
      window.removeEventListener(apiSessionInvalidEvent, close);
    };
  }, [workspace]);
  const titleReady = !!(
    eligible &&
    source &&
    !source.main &&
    source.last_seq &&
    !source.queued &&
    !source.lease_user_id &&
    !source.run_message_id &&
    engine &&
    supportsFileReview(engine)
  );
  const show = (suggest: boolean) => {
    if (
      lock.current ||
      workspace ||
      review ||
      !current() ||
      !place ||
      !agent ||
      !(suggest ? titleReady : localReady)
    )
      return false;
    const input = { account, place, agent, current };
    setDraft("");
    setTitle(undefined);
    setError("");
    try {
      const action = suggest
        ? { title: titleReview(input) }
        : { placeDraft: (text: string) => placeLocalThread(input, text) };
      setReview({ scope, agent, ...action });
    } catch {
      notify({
        tone: "error",
        message:
          "Check this computer and the loaded private history. Credentials cannot be used for a title.",
      });
    }
    return true;
  };
  const key =
    (generate: boolean) =>
    ({ event }: { event: KeyboardEvent }) =>
      !event.repeat &&
      event.keyCode !== 229 &&
      event.target === document.activeElement &&
      show(generate);
  useShortcutHandler("chat.newLocal", key(false), () => localReady && focused());
  useShortcutHandler("thread.regenerateTitle", key(true), () => titleReady && focused());
  const editor = useFavoriteEditor({
    account,
    space: place?.spaceId ?? null,
    scope: localReady && !review && !workspace ? scope : "",
    focused,
    current: () => !!current(),
    resolve: async () => {
      if (!place || !agent) throw Error();
      return editorCheckout({ account, place, agent, current });
    },
  });
  const actions: ActionBarItem[] = [];
  if (canMove && workspaceDevice && agent && place) {
    const begin = (promotion: boolean) => {
      if (!workspaceScope || workspace || review || lock.current || !current()) return;
      try {
        setWorkspace({
          scope: workspaceScope,
          promotion,
          read: reviewThreadWorkspace({ account, agent, place, current }, workspaceDevice),
        });
      } catch {
        notify({
          tone: "error",
          message: "Check this private thread and select this computer before continuing.",
        });
      }
    };
    actions.push({
      id: "move-workspace",
      icon: FolderInput,
      label: "Move thread to folder",
      disabled: !workspaceScope,
      priority: 1,
      onSelect: () => begin(false),
    });
    const projectId = source.promoted_project_id;
    if (projectId)
      actions.push({
        id: "open-thread-project",
        label: "Open thread project",
        icon: FolderOpen,
        priority: 1,
        onSelect: () =>
          void openPromotedProject({ account, place, agent, current }, projectId).catch(() => {
            if (current()) {
              void loadChannel(place);
              notify({
                tone: "error",
                message:
                  "This project is no longer available. Check Projects in your Personal Space.",
              });
            }
          }),
      });
    else if (!place.projectId && !agent.project_id)
      actions.push({
        id: "turn-into-project",
        label: "Turn into project",
        icon: FolderPlus,
        priority: 1,
        disabled: !workspaceScope,
        onSelect: () => begin(true),
      });
  }
  if (localReady)
    actions.push({
      id: "project-editor",
      icon: SquareArrowOutUpRight,
      label: "Open project checkout in editor",
      priority: 1,
      shortcut: editor.shortcut || undefined,
      onSelect: () => {
        editor.begin();
      },
    });
  if (localReady)
    actions.push({
      id: "local-thread",
      icon: FilePenLine,
      label: "New local thread in this project",
      priority: 1,
      shortcut: localKey || undefined,
      onSelect: () => show(false),
    });
  if (titleReady)
    actions.push({
      id: "thread-title",
      icon: TextCursorInput,
      label: "Suggest a thread title",
      priority: 1,
      shortcut: titleKey || undefined,
      onSelect: () => show(true),
    });
  if (workspace && workspace.scope === workspaceScope) {
    const close = () => setWorkspace((active) => (active === workspace ? undefined : active));
    if (workspace.promotion && place)
      return {
        actions,
        dialog: (
          <ThreadProjectDialog
            read={workspace.read}
            onClose={close}
            onCreated={() => {
              close();
              if (current()) {
                void loadChannel(place);
                notify({ message: "Project created. Choose Open thread project to view it." });
              }
            }}
          />
        ),
      };
    return {
      actions,
      dialog: (
        <ThreadWorkspaceDialog
          read={workspace.read}
          onClose={close}
          onMoved={() => {
            close();
            if (place) {
              const channelScope = JSON.stringify([place.spaceId, place.channelId]);
              void workspace
                .read(new AbortController().signal)
                .then((info) => {
                  const candidate =
                    info &&
                    typeof info === "object" &&
                    "folder" in info &&
                    typeof info.folder === "string"
                      ? info.folder
                      : project;
                  if (candidate) {
                    bindThreadWorktree(channelScope, {
                      threadId: place.threadId,
                      channelId: place.channelId,
                      spaceId: place.spaceId,
                      worktreePath: candidate,
                    });
                  }
                })
                .catch(() => undefined);
            }
            if (current()) notify({ message: "Working folder updated for the next local turn." });
          }}
        />
      ),
    };
  }
  if (!review || !scope || review.scope !== scope || agent !== review.agent || !engine)
    return { actions, dialog: editor.dialog };
  const clear = () => {
    setDraft("");
    setTitle(undefined);
    setReview(undefined);
  };
  const accept = async () => {
    if (lock.current) return;
    if (!current()) {
      clear();
      return;
    }
    const token = Symbol();
    lock.current = token;
    setBusy(true);
    setError("");
    const end = (message?: string) => {
      if (lock.current !== token) return;
      lock.current = undefined;
      cancel.current = undefined;
      setBusy(false);
      if (message) setError(message);
    };
    if (review.title && title === undefined) {
      cancel.current = review.title.start((state) => {
        if (lock.current !== token) return;
        if (state.phase === "completed") {
          try {
            setTitle(checkedTitle(state.message.content));
            end();
          } catch {
            end("The CLI didn’t return one safe title. Try again or use Rename.");
          }
        } else if (state.phase === "failed")
          end("Couldn’t generate a title. Check the thread and your local CLI.");
        else if (state.phase === "stopped") end("Stopped. The title is unchanged.");
      });
      return;
    }
    try {
      if (review.placeDraft) await review.placeDraft(draft);
      else if (review.title && title !== undefined) await review.title.save(title);
      if (lock.current === token) clear();
      end();
    } catch {
      end(
        review.placeDraft
          ? "Check your private agent and this computer. An empty thread may exist. Nothing was sent."
          : "Check the title and reopen this thread before retrying.",
      );
    }
  };
  const dialog = (
    <PrivateThreadDialog
      action={review.placeDraft ? "draft" : title === undefined ? "suggest" : "rename"}
      agent={agent.name}
      engine={ENGINE_NAMES[engine]}
      project={project || "this project"}
      preview={review.title?.preview}
      text={title ?? draft}
      onChange={title === undefined ? setDraft : setTitle}
      busy={busy}
      error={error}
      onStop={review.title && title === undefined ? () => void cancel.current?.() : undefined}
      onClose={() => {
        if (!lock.current) clear();
      }}
      onAccept={() => void accept()}
    />
  );
  return { actions, dialog };
}
