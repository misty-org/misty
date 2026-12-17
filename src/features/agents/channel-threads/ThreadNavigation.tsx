// T3 Code RecentThreadSwitcher.tsx, recentThreadVisitsStore.ts and
// useThreadLifecycle.tsx at 3230a8a3 (MIT © 2026 T3 Tools Inc.).
import { useLayoutEffect, useRef, useState, type RefObject } from "react";
import { AppWindow, Mail, MailOpen, PanelsTopLeft } from "lucide-react";
import { RecentThreadSwitcher, notify, type ActionBarItem } from "@misty/ui";
import {
  claimShortcuts,
  shortcutBindingMatches,
  useShortcutHandler,
  useShortcutLabel,
} from "@/features/shortcuts";
import { useWorkspaceViewShown } from "@/features/app-windows";
import { panelIdentity, panelThread } from "@/features/agents/context-panel/panes/panel_thread";
import { useThreadStore } from "./thread_store";
import { useThreadUnread, toggleThreadRead } from "./thread_read";
import { switchThreadWindow, returningThread } from "./thread_window";
import { threadTitleOf } from "./thread_actions";
import {
  openSwitcher,
  tapTarget,
  updateSwitcher,
  switcherKeyEvent,
  type SwitcherOpen,
  type SwitcherEvent,
} from "./recent_thread_switcher";
import { recentThreadList } from "./recent_thread_visits";
import type { ThreadPlace, AgentThreadRow } from "./thread_types";

const visits = new Map<string, readonly string[]>();
const forbidden =
  ".xterm,.cm-editor,[data-terminal-pane],[data-herdr-stage],[data-private-editor],[data-browser-shortcuts],[data-tab-kept],[hidden]";
const layers =
  "[role=dialog]:not([data-state=closed]),[role=menu],[role=alertdialog],[data-misty-layer-portal]:not([data-state=closed]),[data-misty-dictating]";
const showDelay = 200;

function remember(scope: string, id: string) {
  const prior = visits.get(scope) ?? [];
  visits.set(scope, [id, ...prior.filter((key) => key !== id)]);
}

type Show = { open: SwitcherOpen; scope: string; rows: Map<string, AgentThreadRow> };
type Controller = { dispatch(event: SwitcherEvent): void; close(): void };

export function useThreadNavigation({
  account,
  place,
  root,
  enabled,
  title,
  onOpen,
}: {
  account: string;
  place?: ThreadPlace;
  root: RefObject<HTMLElement | null>;
  enabled: boolean;
  title: string;
  onOpen(id: string): void;
}) {
  const shown = useWorkspaceViewShown();
  const identity = enabled ? panelIdentity() : "";
  const channel = useThreadStore((s) => (place ? s.channels[place.channelId] : undefined));
  const unread = useThreadUnread();
  const target =
    enabled && shown && place
      ? { account, origin: place, writable: false, single: false }
      : undefined;
  const scope = JSON.stringify([
    identity,
    account,
    place?.spaceId,
    place?.projectId,
    place?.agentId,
    place?.channelId,
  ]);
  const current = target && panelThread(target, target.origin.threadId, identity);
  const [display, setDisplay] = useState<Show>();
  const controller = useRef<Controller | null>(null);
  const active = useRef<string | null>(null);
  const readKey = useShortcutLabel("thread.toggleRead");
  const popKey = useShortcutLabel("thread.popout");
  const currentId = current?.id;
  const source = current ? JSON.stringify([scope, current.id]) : null;
  useLayoutEffect(() => {
    active.current = source;
    if (currentId && source) remember(scope, currentId);
    return () => {
      active.current = null;
      controller.current?.close();
    };
  }, [source, scope, currentId]);

  const valid = (id?: string) => {
    if (
      !target ||
      !source ||
      active.current !== source ||
      !root.current?.isConnected ||
      root.current.closest(forbidden) ||
      document.visibilityState === "hidden"
    )
      return;
    const row = panelThread(target, id ?? target.origin.threadId, identity);
    return row && !row.importing ? row : undefined;
  };
  const focused = () => {
    const field = document.activeElement;
    return !!(
      field &&
      root.current?.contains(field) &&
      !field.closest(forbidden + ",[inert],[aria-hidden=true]") &&
      !document.querySelector(layers) &&
      valid()
    );
  };
  const begin = (event: KeyboardEvent, backwards: boolean) => {
    if (
      !current ||
      !target ||
      !channel ||
      event.target !== document.activeElement ||
      event.repeat ||
      event.keyCode === 229 ||
      !focused()
    )
      return false;
    const rows = new Map(
      channel.threads.filter((row) => valid(row.id)).map((row) => [row.id, row]),
    );
    const { keys, ownCount } = recentThreadList(visits.get(scope) ?? [], new Set(rows.keys()), () =>
      Array.from(rows.values(), (row) => ({
        key: row.id,
        recentUse: Date.parse(row.updated_at) || 0,
      })),
    );
    const options = { backwards, ownCount, covered: keys[0] !== current.id };
    const open = (id: string | null) => {
      if (id && valid(id) && id !== current.id && valid()) {
        remember(scope, id);
        onOpen(id);
      }
    };
    if (!event.ctrlKey) {
      const id = tapTarget(keys, options);
      if (!id) return false;
      open(id);
      return true;
    }
    let state = openSwitcher(keys, options).state;
    if (!state) return false;
    event.stopImmediatePropagation();
    const allowed = () => {
      const field = document.activeElement;
      if (
        !field ||
        field.closest(forbidden) ||
        document.documentElement.dataset.shortcutCapture === "true" ||
        !valid()
      )
        return false;
      const dialog = field.closest("[role=dialog]");
      if (dialog?.querySelector("[data-recent-threads]")) return true;
      return !!root.current?.contains(field) && !document.querySelector(layers);
    };
    const dispatch = (input: SwitcherEvent) => {
      if (!state) return;
      if (!allowed()) {
        close();
        return;
      }
      const result = updateSwitcher(state, input);
      state = result.state;
      if (!state) {
        close();
        open(result.switchTo);
        return;
      }
      if (state.shown) setDisplay({ scope, open: state, rows });
    };
    const down = (press: KeyboardEvent) => {
      if (
        !allowed() ||
        press.isComposing ||
        press.keyCode === 229 ||
        press.getModifierState("AltGraph")
      ) {
        close();
        return;
      }
      const command = shortcutBindingMatches("thread.recent.next", press)
        ? "thread.recent.next"
        : shortcutBindingMatches("thread.recent.previous", press)
          ? "thread.recent.previous"
          : null;
      const action = switcherKeyEvent(press, command);
      if (!action && ["Control", "Shift", "Alt", "Meta"].includes(press.key)) return;
      press.preventDefault();
      press.stopImmediatePropagation();
      if (action) dispatch(action);
    };
    const up = (press: KeyboardEvent) => {
      if (press.key === "Control") dispatch({ type: "commit" });
    };
    const outside = () => {
      if (!state?.shown) close();
    };
    const release = claimShortcuts(document.documentElement, () => !!state && allowed());
    const close = () => {
      state = null;
      clearTimeout(timer);
      release();
      window.removeEventListener("blur", close);
      window.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("keydown", down, true);
      window.removeEventListener("keyup", up, true);
      document.removeEventListener("visibilitychange", close);
      controller.current = null;
      setDisplay(undefined);
    };
    controller.current = { dispatch, close };
    window.addEventListener("blur", close);
    window.addEventListener("pointerdown", outside, true);
    window.addEventListener("keydown", down, true);
    window.addEventListener("keyup", up, true);
    document.addEventListener("visibilitychange", close);
    const timer = window.setTimeout(() => dispatch({ type: "show" }), showDelay);
    return true;
  };
  useShortcutHandler("thread.recent.next", ({ event }) => begin(event, false), focused);
  useShortcutHandler("thread.recent.previous", ({ event }) => begin(event, true), focused);
  const readable = (row: AgentThreadRow) =>
    !!row.last_seq && !row.lease_user_id && !row.run_message_id;
  const toggle = () => {
    const row = valid();
    if (!row || !place || !readable(row) || row.last_seq !== current?.last_seq) return false;
    const marked = toggleThreadRead(row, place.projectId);
    notify({ message: marked ? "Marked unread in this window" : "Marked read in this window" });
    return true;
  };
  const pop = () => {
    if (!place || !valid()?.last_seq) return false;
    void switchThreadWindow(account, place, () => !!valid()?.last_seq);
    return true;
  };
  const localKey =
    (action: () => boolean) =>
    ({ event }: { event: KeyboardEvent }) =>
      event.target === document.activeElement && !event.repeat && event.keyCode !== 229 && action();
  useShortcutHandler("thread.toggleRead", localKey(toggle), focused);
  useShortcutHandler("thread.popout", localKey(pop), focused);
  const actions: ActionBarItem[] = [];
  if (current && place && current.last_seq > 0) {
    const back = returningThread(account, place);
    actions.push({
      id: "thread-window",
      icon: back ? PanelsTopLeft : AppWindow,
      label: back ? "Return to original window" : "Open thread in new window",
      shortcut: popKey || undefined,
      priority: 1,
      onSelect: pop,
    });
    if (readable(current)) {
      const isUnread = unread(current, place.projectId);
      actions.push({
        id: "thread-read",
        icon: isUnread ? MailOpen : Mail,
        label: isUnread ? "Mark read in this window" : "Mark unread in this window",
        shortcut: readKey || undefined,
        priority: 1,
        onSelect: toggle,
      });
    }
  }
  const dialog =
    display && current && place && display.scope === scope ? (
      <RecentThreadSwitcher
        rows={display.open.order.map((id) => {
          const row = display.rows.get(id)!;
          return {
            id,
            title: row.main ? title : threadTitleOf(row.title ?? undefined, false),
            working: !!row.lease_user_id,
            unread: unread(row, place.projectId),
            current: row.id === current.id,
          };
        })}
        highlight={display.open.highlight}
        onChoose={(index) => controller.current?.dispatch({ type: "choose", index })}
        onCancel={() => controller.current?.close()}
      />
    ) : null;
  return { actions, dialog };
}
