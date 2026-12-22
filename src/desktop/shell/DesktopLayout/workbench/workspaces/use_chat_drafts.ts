import { useCallback, useLayoutEffect, useRef, useState, type SetStateAction } from "react";
import type { TerminalAgentId } from "@/features/agents";

interface ChatDraft {
  id: string;
  prompt: string;
  engine: TerminalAgentId;
}

// The keyed workspace owns unsent prompts. Only engine-backed drafts become tabs.
export function useChatDrafts(
  workspaceKey: string,
  initialEngine: TerminalAgentId | undefined,
  live?: string,
) {
  const [drafts, setDrafts] = useState<ChatDraft[]>([]);
  const [selected, select] = useState("");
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
  const create = useCallback((engine: TerminalAgentId) => {
    initialized.current = true;
    const next = { id: "draft-" + crypto.randomUUID(), prompt: "", engine };
    setDrafts((all) => [...all, next]);
    select(next.id);
  }, []);
  useLayoutEffect(() => {
    if (live) initialized.current = true;
    if (!initialized.current && initialEngine) create(initialEngine);
  }, [initialEngine, live, create]);
  const setPrompt = useCallback(
    (value: SetStateAction<string>) => {
      setDrafts((all) =>
        all.map((draft) =>
          draft.id === id
            ? { ...draft, prompt: typeof value === "function" ? value(draft.prompt) : value }
            : draft,
        ),
      );
    },
    [id],
  );
  const setEngine = useCallback(
    (engine: TerminalAgentId) => {
      setDrafts((all) => all.map((draft) => (draft.id === id ? { ...draft, engine } : draft)));
    },
    [id],
  );
  function remove(target: string) {
    setDrafts((all) => all.filter((draft) => draft.id !== target));
  }
  function detach(id: string) {
    setClosed((before) => new Set(before).add(id));
  }
  return { closed, detach, drafts, current, create, select, remove, setPrompt, setEngine };
}
