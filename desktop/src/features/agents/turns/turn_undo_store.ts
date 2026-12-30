import { useEffect } from "react";
import { create } from "zustand";
import { turnUndoStatus, type TurnUndoResult, type TurnUndoStatusItem } from "@/native/turn_undo";
import { checkoutChanged, checkoutFilesChanged } from "@/shared/lib/checkout_updates";
import { hasTauriInternals } from "@/shared/platform/tauri";

interface TurnUndoStoreState {
  byConversation: Record<string, Record<string, TurnUndoStatusItem>>;
}

export const useTurnUndoStore = create<TurnUndoStoreState>(() => ({
  byConversation: {},
}));

const inFlight = new Map<string, Promise<void>>();
const checkedRuns = new Set<string>();

export async function refreshTurnUndoStatus(conversationId: string): Promise<void> {
  if (!conversationId || !hasTauriInternals()) return;
  const active = inFlight.get(conversationId);
  if (active) return active;
  const load = turnUndoStatus(conversationId)
    .then((items) => {
      const next: Record<string, TurnUndoStatusItem> = {};
      for (const item of items) {
        next[item.runId] = item;
        checkedRuns.add(`${conversationId}:${item.runId}`);
      }
      useTurnUndoStore.setState((state) => ({
        byConversation: {
          ...state.byConversation,
          [conversationId]: next,
        },
      }));
    })
    .catch(() => undefined)
    .finally(() => {
      inFlight.delete(conversationId);
    });
  inFlight.set(conversationId, load);
  return load;
}

export function recordTurnUndone(result: TurnUndoResult): void {
  useTurnUndoStore.setState((state) => {
    const existing = state.byConversation[result.conversationId] ?? {};
    const prev = existing[result.runId];
    return {
      byConversation: {
        ...state.byConversation,
        [result.conversationId]: {
          ...existing,
          [result.runId]: {
            runId: result.runId,
            turnNumber: result.turnNumber,
            fileCount: prev?.fileCount ?? result.restoredFiles.length,
            artifactCount: prev?.artifactCount ?? result.revertedArtifacts.length,
            revertedAtMs: result.revertedAtMs,
            engineRolledBack: result.engineRolledBack,
          },
        },
      },
    };
  });
  if (result.folder) {
    checkoutChanged(result.folder);
    checkoutFilesChanged(result.folder);
  }
}

export function useTurnUndoStatus(
  conversationId: string | undefined,
  runId: string | undefined,
  enabled: boolean,
): TurnUndoStatusItem | undefined {
  const item = useTurnUndoStore((state) =>
    conversationId && runId ? state.byConversation[conversationId]?.[runId] : undefined,
  );
  useEffect(() => {
    if (!enabled || !conversationId || !runId || !hasTauriInternals()) return;
    const key = `${conversationId}:${runId}`;
    if (item || checkedRuns.has(key)) return;
    checkedRuns.add(key);
    void refreshTurnUndoStatus(conversationId);
  }, [conversationId, enabled, item, runId]);
  return item;
}
