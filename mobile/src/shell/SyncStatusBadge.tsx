import { Badge, Press, StateMark } from "@misty/ui-native";
import { useMemo } from "react";
import { useAgents } from "@/model/agent_store";
import { useLive } from "@/model/live";
import { useStore } from "@/model/store";

export type MobileSyncState = "synced" | "syncing" | "offline_waiting" | "error";

export interface MobileSyncSummary {
  state: MobileSyncState;
  label: string;
  pendingCount: number;
  detail?: string;
}

/**
 * Computes worst-problem-first sync state from the phone's live connection, cached conversations,
 * pending message queue, and unsent local drafts.
 */
export function useMobileSyncSummary(conversationId?: string): MobileSyncSummary {
  const liveState = useLive((s) => s.state);
  const conversations = useStore((s) => s.conversations);
  const storeProblem = useStore((s) => s.problem);
  const drafts = useAgents((s) => s.drafts);

  return useMemo(() => {
    const scope = conversationId
      ? conversations.filter((item) => item.id === conversationId)
      : conversations;

    const queuedCount = scope.reduce((sum, item) => sum + item.queued.length, 0);
    const localOnlyCount = scope.filter((item) => item.revision === 0).length;
    const itemError = scope.find((item) => Boolean(item.problem))?.problem;
    const hasDraft = conversationId
      ? Boolean(drafts[conversationId]?.trim())
      : Object.values(drafts).some((text) => Boolean(text?.trim()));
    const pendingCount = queuedCount + localOnlyCount;
    const disconnected = liveState === "off" || liveState === "waiting";

    if (itemError || (!conversationId && storeProblem)) {
      return {
        state: "error",
        label: "Sync error",
        pendingCount,
        detail: itemError || storeProblem,
      };
    }

    if (disconnected) {
      return {
        state: "offline_waiting",
        label:
          pendingCount > 0
            ? `Waiting offline (${pendingCount})`
            : hasDraft
              ? "Offline draft"
              : "Offline cache",
        pendingCount,
      };
    }

    if (liveState === "connecting" || localOnlyCount > 0) {
      return {
        state: "syncing",
        label: pendingCount > 0 ? `Syncing (${pendingCount})` : "Syncing",
        pendingCount,
      };
    }

    if (queuedCount > 0) {
      return {
        state: "offline_waiting",
        label: `Waiting (${queuedCount})`,
        pendingCount: queuedCount,
      };
    }

    return {
      state: "synced",
      label: "Synced",
      pendingCount: 0,
    };
  }, [conversationId, conversations, drafts, liveState, storeProblem]);
}

const badgeToneFor: Record<MobileSyncState, "green" | "blue" | "amber" | "red"> = {
  synced: "green",
  syncing: "blue",
  offline_waiting: "amber",
  error: "red",
};

const markStateFor: Record<MobileSyncState, "done" | "working" | "waiting" | "failed"> = {
  synced: "done",
  syncing: "working",
  offline_waiting: "waiting",
  error: "failed",
};

/**
 * Compact sync status pill for mobile Work / conversation headers.
 * Shows when conversations are synced vs waiting offline in the local cache / pending queue.
 */
export function SyncStatusBadge({
  conversationId,
  hideWhenSynced = false,
  onPress,
  className,
}: {
  /** Scope the badge to one conversation, or omit for an account-wide worst-problem-first summary. */
  conversationId?: string;
  hideWhenSynced?: boolean;
  onPress?: () => void;
  className?: string;
}) {
  const summary = useMobileSyncSummary(conversationId);

  if (hideWhenSynced && summary.state === "synced") return null;

  const badge = (
    <Badge
      tone={badgeToneFor[summary.state]}
      label={summary.label}
      mark={<StateMark state={markStateFor[summary.state]} />}
      className={className}
    />
  );

  if (!onPress) return badge;

  return (
    <Press
      accessibilityRole="button"
      accessibilityLabel={
        summary.detail ? `${summary.label}, ${summary.detail}` : summary.label
      }
      onPress={onPress}
      hitSlop={6}
    >
      {badge}
    </Press>
  );
}
