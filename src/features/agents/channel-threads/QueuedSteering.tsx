// Adapted from T3 Code QueuedRunsControl.tsx and ChatView.tsx (3230a8a3,
// MIT © 2026 T3 Tools Inc.). A reviewed, private, exact-head transfer.
import { useContext, useLayoutEffect, useRef, useState } from "react";
import { CornerDownLeft } from "lucide-react";
import { Button, Tooltip, QueuedSteeringDialog } from "@misty/ui";
import { useShortcutHandler, useShortcutLabel } from "@/features/shortcuts";
import { useWorkspaceViewFocused } from "@/features/app-windows";
import { SideChatAccess } from "@/features/agents/conversations/view/side_chat_drafts";
import { panelIdentity, panelThread } from "@/features/agents/context-panel/panes/panel_thread";
import { queueEditor } from "./queue_editor";
import { myId, queuedSteeringTarget, steerThreadTurn } from "./thread_runner";
import { refreshQueue, rememberRow, useThreadStore } from "./thread_store";
import { threadAPI } from "./thread_api";
import type { ThreadPlace, OpenedQueueEntry } from "./thread_types";
import { selectedOtherDevice } from "./attachment_access";
import { useChannelDevicesStore } from "./channel_hosting";

type Review = { prompt: string; confirm: () => Promise<void> };
const changed =
  "The first queued prompt or active reply changed. Review the queue before trying again.";
const unknown =
  "Check your queue and private comments before trying again. Misty couldn’t confirm the move.";
const unconfirmed =
  "The prompt is in your private comments. Check the reply before resending. Steering wasn’t confirmed.";

function eligible(entry: OpenedQueueEntry | undefined, account: string, thread: string) {
  const row = entry?.row;
  const data = row?.body;
  return !!(
    entry &&
    !entry.failed &&
    row &&
    row.sender_user_id === account &&
    row.thread_id === thread &&
    row.id &&
    row.client_nonce &&
    /^[0-9a-f]{64}$/.test(row.revision ?? "") &&
    !row.target_device_id &&
    !row.host_only &&
    // A registered desktop's explicit self pin has a null destination.
    // Only the server can prove it belongs to this exact active prompt.
    (!row.target_pinned || row.target_device_id === null) &&
    data &&
    typeof data === "object" &&
    Object.keys(data).length === 2 &&
    "v" in data &&
    data.v === 1 &&
    "text" in data &&
    data.text === entry.text &&
    entry.text.trim() &&
    !entry.text.trimStart().startsWith("/")
  );
}

export function QueuedSteering({
  account,
  place,
  run,
  entry,
}: {
  account: string;
  place: ThreadPlace;
  run: string;
  entry?: OpenedQueueEntry;
}) {
  const target = useContext(SideChatAccess);
  const focused = useWorkspaceViewFocused();
  const trigger = useRef<HTMLButtonElement>(null);
  const active = useRef<symbol | undefined>(undefined);
  const lock = useRef(false);
  const [review, setReview] = useState<Review>();
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const shortcut = useShortcutLabel("thread.steerQueuedMessage");
  const scope =
    target?.single &&
    target.writable &&
    target.account === account &&
    target.origin.threadId === place.threadId &&
    target.origin.projectId === place.projectId &&
    target.origin.spaceId === place.spaceId &&
    target.origin.channelId === place.channelId &&
    target.origin.agentId === place.agentId &&
    focused
      ? panelIdentity()
      : "";
  const { spaceId, channelId, threadId } = place;
  useLayoutEffect(() => {
    active.current = scope ? Symbol() : undefined;
    setReview(undefined);
    setPending(false);
    setError("");
    lock.current = false;
    return () => {
      active.current = undefined;
    };
  }, [scope]);
  const shown = !!(scope && eligible(entry, account, threadId));
  function show() {
    if (!target || !scope || !entry || !shown || lock.current || review || !active.current)
      return false;
    const ticket = active.current;
    const initial = queuedSteeringTarget(place, run, account);
    const prepared = queueEditor(place, entry, account, myId);
    const editor = prepared.editor;
    const device = useChannelDevicesStore.getState().localDeviceId;
    function live() {
      if (
        !target ||
        active.current !== ticket ||
        !device ||
        document.visibilityState === "hidden" ||
        panelIdentity() !== scope ||
        !initial
      )
        return false;
      const local = useChannelDevicesStore.getState();
      const current = queuedSteeringTarget(place, run, account);
      const row = panelThread(target, threadId, scope);
      return (
        local.localDeviceId === device &&
        !selectedOtherDevice(local, channelId) &&
        !!current &&
        current.nonce === initial.nonce &&
        current.message_id === initial.message_id &&
        current.connection_id === initial.connection_id &&
        row?.lease_user_id === account &&
        row.run_sender_user_id === account &&
        row.run_message_id === initial.message_id
      );
    }
    const { id, client_nonce } = entry.row;
    const prompt = entry.text;
    const ready = () =>
      live() &&
      prepared.current() &&
      useThreadStore.getState().threads[threadId]?.queue[0]?.row.id === id;
    const confirm = async () => {
      if (!initial || !editor || !ready()) throw Error(changed);
      const stamp = { edit_id: crypto.randomUUID(), expected_revision: editor.revision };
      let consumed = false;
      let failure = changed;
      try {
        const result = await editor.request({ ...stamp, action: "acquire" });
        if (result.status !== "held" || !ready()) throw Error();
        failure = unknown;
        const note = await threadAPI.takeQueuedSteering(
          spaceId,
          channelId,
          threadId,
          id,
          { ...stamp, message_id: initial.message_id, connection_id: initial.connection_id },
          ready,
        );
        if (
          !note?.id ||
          note.kind !== "comment" ||
          note.thread_id !== threadId ||
          note.sender_user_id !== account ||
          note.client_nonce !== client_nonce ||
          !note.body ||
          typeof note.body !== "object" ||
          Object.keys(note.body).length !== 2 ||
          !("v" in note.body) ||
          note.body.v !== 1 ||
          !("text" in note.body) ||
          note.body.text !== prompt
        )
          throw Error();
        consumed = true;
        failure = unconfirmed;
        if (!live()) throw Error();
        void rememberRow(place, note).catch(() => undefined);
        // No await between the final identity check and the existing CLI call.
        if (!(await steerThreadTurn(place, prompt))) throw Error();
      } catch {
        throw Error(failure);
      } finally {
        // The server consumes a successful hold together with the entry.
        if (!consumed) void editor.request({ ...stamp, action: "release" }).catch(() => undefined);
        if (active.current === ticket && panelIdentity() === scope)
          void refreshQueue(place).catch(() => undefined);
      }
    };
    setError(initial && editor && ready() ? "" : changed);
    setReview({ prompt, confirm });
    return true;
  }
  useShortcutHandler(
    "thread.steerQueuedMessage",
    ({ event }) => {
      if (event.isComposing || event.keyCode === 229 || event.repeat) return false;
      return show();
    },
    () => {
      const parent = trigger.current?.closest(".agents-chat");
      const field = document.activeElement;
      return !!(
        shown &&
        parent &&
        field &&
        parent.contains(field) &&
        !field.closest(
          ".xterm,.cm-editor,[data-private-editor],[data-terminal-pane],[data-herdr-stage],[data-browser-shortcuts],[hidden],[inert],[data-tab-kept],[aria-hidden=true]",
        ) &&
        !document.querySelector(
          "[data-misty-dictating],[role=dialog]:not([data-state=closed]),[role=alertdialog],[role=menu],[data-misty-layer-portal]:not([data-state=closed])",
        )
      );
    },
  );
  if (!scope) return null;
  async function accept() {
    if (!review || error || lock.current) return;
    const ticket = active.current;
    if (!ticket) return;
    lock.current = true;
    setPending(true);
    try {
      await review.confirm();
      if (active.current === ticket && panelIdentity() === scope) setReview(undefined);
    } catch (reason) {
      if (active.current === ticket && panelIdentity() === scope)
        setError(
          reason instanceof Error && [changed, unknown, unconfirmed].includes(reason.message)
            ? reason.message
            : unknown,
        );
    } finally {
      if (active.current === ticket && panelIdentity() === scope) {
        lock.current = false;
        setPending(false);
      }
    }
  }
  return (
    <>
      {shown && (
        <Tooltip content="Review your first queued message" shortcut={shortcut || undefined}>
          <Button
            ref={trigger}
            variant="quiet"
            icon={CornerDownLeft}
            onClick={() => show()}
            disabled={pending}
          >
            Steer with first message
          </Button>
        </Tooltip>
      )}
      {review && (
        <QueuedSteeringDialog
          pending={pending}
          prompt={review.prompt}
          error={error}
          onClose={() => {
            if (!lock.current) setReview(undefined);
          }}
          onSteer={() => void accept()}
        />
      )}
    </>
  );
}
