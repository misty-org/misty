import { useCallback, type SetStateAction } from "react";
import { create } from "zustand";

// What is written but not sent in each running chat, kept while its page or block is hidden.
const useSessionDrafts = create<Record<string, string>>(() => ({}));

export function useSessionDraft(scope: string, workspaceId: string, target: string) {
  const key = JSON.stringify([scope, workspaceId, target]);
  const draft = useSessionDrafts((all) => all[key] ?? "");
  const setDraft = useCallback(
    (value: SetStateAction<string>) =>
      useSessionDrafts.setState((all) => {
        const before = all[key] ?? "";
        const next = typeof value === "function" ? value(before) : value;
        if (next === before) return all;
        if (next) return { ...all, [key]: next };
        const { [key]: _sent, ...rest } = all;
        return rest;
      }, true),
    [key],
  );
  return [draft, setDraft] as const;
}
