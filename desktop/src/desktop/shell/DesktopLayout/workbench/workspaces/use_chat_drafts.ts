import { useCallback, useLayoutEffect, useRef, useState, type SetStateAction } from "react";
import { create } from "zustand";
import type { TerminalAgentId } from "@/features/agents";

interface ChatDraft {
  id: string;
  prompt: string;
  engine: TerminalAgentId;
}
interface WorkspaceChats {
  drafts: readonly ChatDraft[];
  selected: string;
}
const none: WorkspaceChats = { drafts: [], selected: "" };

// In memory only. Work and Editor show the same unsent chats, and hiding one keeps its text.
const useWorkspaceChats = create<Record<string, WorkspaceChats>>(() => ({}));
const change = (key: string, next: (chats: WorkspaceChats) => WorkspaceChats) =>
  useWorkspaceChats.setState((all) => ({ ...all, [key]: next(all[key] ?? none) }));

// The keyed workspace owns unsent prompts. Only engine-backed drafts become tabs.
export function useChatDrafts(
  workspaceKey: string,
  initialEngine: TerminalAgentId | undefined,
  live?: string,
) {
  const { drafts, selected } = useWorkspaceChats((all) => all[workspaceKey] ?? none);
  const select = useCallback(
    (id: string) => change(workspaceKey, (chats) => ({ ...chats, selected: id })),
    [workspaceKey],
  );
  // Closing a tab detaches its view. Overview and the Agents list still own the live session.
  const closedKey = workspaceKey + ".closed-tabs";
  const [closed, setClosed] = useState<Set<string>>(() => {
    try {
      const ids: unknown = JSON.parse(sessionStorage.getItem(closedKey) ?? "[]");
      return new Set<string>(Array.isArray(ids) ? ids.filter((id) => typeof id === "string") : []);
    } catch {
      return new Set<string>();
    }
  });
  useLayoutEffect(() => {
    if (!live || !closed.has(live)) return;
    const next = new Set(closed);
    next.delete(live);
    setClosed(next);
  }, [live, closed]);
  useLayoutEffect(() => {
    try {
      if (closed.size) sessionStorage.setItem(closedKey, JSON.stringify([...closed].slice(-100)));
      else sessionStorage.removeItem(closedKey);
    } catch {
      // The view still tracks detached tabs in memory.
    }
  }, [closedKey, closed]);
  const initialized = useRef(false);
  const current = drafts.find((draft) => draft.id === selected) ?? drafts[0];
  const id = current?.id;
  const create = useCallback(
    (engine: TerminalAgentId) => {
      initialized.current = true;
      const next = { id: "draft-" + crypto.randomUUID(), prompt: "", engine };
      change(workspaceKey, (chats) => ({ drafts: [...chats.drafts, next], selected: next.id }));
    },
    [workspaceKey],
  );
  useLayoutEffect(() => {
    // The other page showing this workspace may have started the first chat already.
    if (live || useWorkspaceChats.getState()[workspaceKey]?.drafts.length)
      initialized.current = true;
    if (!initialized.current && initialEngine) create(initialEngine);
  }, [initialEngine, live, create, workspaceKey]);
  const setPrompt = useCallback(
    (value: SetStateAction<string>) =>
      change(workspaceKey, (chats) => ({
        ...chats,
        drafts: chats.drafts.map((draft) =>
          draft.id === id
            ? { ...draft, prompt: typeof value === "function" ? value(draft.prompt) : value }
            : draft,
        ),
      })),
    [workspaceKey, id],
  );
  function remove(target: string) {
    change(workspaceKey, (chats) => ({
      ...chats,
      drafts: chats.drafts.filter((draft) => draft.id !== target),
    }));
  }
  function detach(id: string) {
    setClosed((before) => new Set(before).add(id));
  }
  return { closed, detach, drafts, current, create, select, remove, setPrompt };
}
