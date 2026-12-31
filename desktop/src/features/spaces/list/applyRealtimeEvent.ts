import { useSpaceRolesStore } from "@/features/spaces/roles/spaceRolesStore";
import { useSpaceExpressionStore } from "@/features/spaces/chat/emoji/spaceExpressionStore";
import * as accessErrors from "@/features/spaces/api/accessErrors";
import type { SpaceEvent } from "@/features/spaces/api/dto/entities";
import { beginRealtimeEvent, finishRealtimeEvent } from "@/features/spaces/api/realtimeCursor";
import { errorText } from "@/shared/lib/format";
import { readAvatarDecoration } from "@/shared/lib/avatarDecoration";
import { useUserStore } from "@/features/account/core";
import {
  mergeSpaceMessages,
  messageFromSpaceEvent,
  noteDeletedSpaceMessage,
  patchedBySpaceEvent,
  withThreadReply,
  withoutThreadReply,
} from "@misty/work/spaces/messageList";
import { coalescedReload } from "@misty/work/realtime/coalescedReload";
import { permissionsTopic } from "@misty/work/permissions/permissionsApi";
import { sharedWorkspaceTopic } from "@misty/work/spaces/sharedWorkspaces";
import { spacePermissionsEvent } from "@/shared/lib/spacePermissionsEvent";
import { dispatchArtifactEvent } from "@/features/spaces/artifacts/artifactEvents";
import {
  applySpaceChatReadMarker,
  reloadSpaceConversations,
  reloadSpaceConversationsForMessage,
} from "@/features/spaces/chat/spaceConversationsResource";
import type { SpacesStore } from "./spacesStoreTypes";
import { spacesSnapshotLoadedSince, spacesSnapshotReloadQueued } from "./spacesSnapshotFreshness";
import { spaceReadEvent } from "./spacesResync";

type SpacesSet = (
  partial: Partial<SpacesStore> | ((state: SpacesStore) => Partial<SpacesStore>),
) => void;
interface RealtimeScope {
  currentAccountId(): string;
  accountGeneration(): number;
  resync(): Promise<void>;
  resyncAfterFailure(): Promise<void>;
}

const realtimeApplyBoundMs = 30_000;

const agentEventTypes = new Set(["agent.added", "agent.updated", "agent.removed"]);

const spaceAgentsChanged = (spaceId: string) =>
  window.dispatchEvent(new CustomEvent("misty:space-agents-changed", { detail: { spaceId } }));

const avatarDecorationEvent = "misty:avatar-decoration";

function announceSpaceProfile(event: SpaceEvent) {
  if (event.type !== "space.updated") return;
  const detail: Record<string, unknown> = { spaceId: event.space_id };
  if (typeof event.payload.avatar_version === "number")
    detail.avatar_version = event.payload.avatar_version;
  if ("avatar_decoration" in event.payload)
    detail.avatar_decoration = readAvatarDecoration(event.payload.avatar_decoration);
  if (Object.keys(detail).length > 1)
    window.dispatchEvent(new CustomEvent("misty:space-profile", { detail }));
}

function applyAvatarDecoration(event: SpaceEvent, accountId: string, set: SpacesSet) {
  announceSpaceProfile(event);
  if (!("avatar_decoration" in event.payload)) return;
  const avatar_decoration = readAvatarDecoration(event.payload.avatar_decoration);
  if (event.type === "space.updated") {
    set((state) => ({
      spaces: state.spaces.map((space) =>
        space.id === event.space_id ? { ...space, avatar_decoration } : space,
      ),
    }));
    return;
  }
  const userId = event.payload.user_id;
  if (event.type !== "member.updated" || typeof userId !== "string" || !userId) return;
  set((state) => ({
    membersBySpace: Object.fromEntries(
      Object.entries(state.membersBySpace).map(([spaceId, members]) => [
        spaceId,
        members.some((member) => member.user_id === userId)
          ? members.map((member) =>
              member.user_id === userId ? { ...member, avatar_decoration } : member,
            )
          : members,
      ]),
    ),
  }));
  if (userId === accountId) useUserStore.getState().patchMe({ avatar_decoration });
  window.dispatchEvent(
    new CustomEvent(avatarDecorationEvent, { detail: { userId, avatar_decoration } }),
  );
}

async function reloadSpacesSnapshot(get: () => SpacesStore) {
  const askedAt = Date.now();
  await coalescedReload("spaces", () => get().load({ force: true }));
  if (!spacesSnapshotLoadedSince(askedAt) && !spacesSnapshotReloadQueued())
    throw new Error("The Space list could not be reloaded.");
}

export const spaceTaskEvent = "misty:space-task-event";
export const spaceSharedWorkspaceEvent = "misty:space-shared-workspace";

async function applyRealtimeEvent(
  event: SpaceEvent,
  accountId: string,
  get: () => SpacesStore,
  set: SpacesSet,
  scope: RealtimeScope,
  quiet: boolean,
) {
  if (accountId !== scope.currentAccountId()) return;
  const generation = scope.accountGeneration();
  if (event.type.startsWith("artifact.")) return dispatchArtifactEvent(event);
  if (/^(task|team|project)(_[a-z]+)?\./.test(event.type)) {
    window.dispatchEvent(new CustomEvent(spaceTaskEvent, { detail: event }));
    return;
  }
  if (event.type === sharedWorkspaceTopic || event.type.startsWith(`${sharedWorkspaceTopic}.`)) {
    window.dispatchEvent(new CustomEvent(spaceSharedWorkspaceEvent, { detail: event }));
    return;
  }
  if (event.type === permissionsTopic) {
    window.dispatchEvent(new CustomEvent(spacePermissionsEvent, { detail: event }));
    return;
  }
  if (event.type.startsWith("emoji.")) {
    void useSpaceExpressionStore.getState().loadEmoji(event.space_id, true);
    return;
  }
  if (event.type.startsWith("sticker.")) {
    void useSpaceExpressionStore.getState().loadStickers(event.space_id, true);
    return;
  }
  if (agentEventTypes.has(event.type)) {
    spaceAgentsChanged(event.space_id);
    return;
  }
  if (event.type.startsWith("read.")) {
    if (event.actor_user_id && event.actor_user_id !== accountId) return;
    const conversationId =
      typeof event.payload.conversation_id === "string" ? event.payload.conversation_id : "";
    const inThread =
      typeof event.payload.thread_root_id === "string" && event.payload.thread_root_id !== "";
    const markedUnread = event.payload.unread === true;
    const caughtUp =
      !inThread &&
      !markedUnread &&
      readMarkerCaughtUp(get, event.space_id, conversationId, event.payload.seq);
    window.dispatchEvent(
      new CustomEvent(spaceReadEvent, {
        detail: { spaceId: event.space_id, conversationId, event, caughtUp },
      }),
    );
    if (!inThread) applySpaceChatReadMarker(event.space_id, conversationId, caughtUp);
    return;
  }
  if (event.type.startsWith("thread.")) {
    const conversationId =
      typeof event.payload.conversation_id === "string" ? event.payload.conversation_id : "";
    window.dispatchEvent(
      new CustomEvent("misty:space-message-event", {
        detail: { spaceId: event.space_id, conversationId, event, quiet },
      }),
    );
    return;
  }
  if (event.type.startsWith("message.")) {
    const includedMessage = messageFromSpaceEvent(event);
    const conversationId =
      typeof event.payload.conversation_id === "string" ? event.payload.conversation_id : "";
    const deletedId =
      event.type === "message.deleted" && typeof event.payload.message_id === "string"
        ? event.payload.message_id
        : "";
    if (deletedId) noteDeletedSpaceMessage(deletedId);
    window.dispatchEvent(
      new CustomEvent("misty:space-message-event", {
        detail: { spaceId: event.space_id, conversationId, event, quiet },
      }),
    );
    if (event.type === "message.created" && !includedMessage?.thread_root_id)
      void reloadSpaceConversationsForMessage(event.space_id).catch(() => undefined);
    const deletedRootId =
      deletedId && typeof event.payload.thread_root_id === "string"
        ? event.payload.thread_root_id
        : "";
    const opened = event.space_id in get().messagesBySpace;
    if (!conversationId && deletedId)
      set((state) => {
        if (!(event.space_id in state.messagesBySpace)) return {};
        const kept = (state.messagesBySpace[event.space_id] ?? []).filter(
          (message) => message.id !== deletedId,
        );
        return {
          messagesBySpace: {
            ...state.messagesBySpace,
            [event.space_id]: deletedRootId ? withoutThreadReply(kept, deletedRootId) : kept,
          },
        };
      });
    else if (!conversationId && includedMessage?.thread_root_id) {
      if (event.type === "message.created" && opened)
        set((state) => ({
          messagesBySpace: {
            ...state.messagesBySpace,
            [event.space_id]: withThreadReply(
              state.messagesBySpace[event.space_id] ?? [],
              includedMessage,
            ),
          },
        }));
    } else if (!conversationId && includedMessage) {
      if (opened)
        set((state) => ({
          messagesBySpace: {
            ...state.messagesBySpace,
            [event.space_id]: mergeSpaceMessages(state.messagesBySpace[event.space_id] ?? [], [
              includedMessage,
            ]),
          },
        }));
    } else if (!conversationId && opened) {
      const patched = patchedBySpaceEvent(
        get().messagesBySpace[event.space_id] ?? [],
        event,
        accountId,
      );
      if (patched)
        set((state) => ({
          messagesBySpace: {
            ...state.messagesBySpace,
            [event.space_id]:
              patchedBySpaceEvent(state.messagesBySpace[event.space_id] ?? [], event, accountId) ??
              state.messagesBySpace[event.space_id] ??
              [],
          },
        }));
      else
        await coalescedReload(`messages:${event.space_id}`, () =>
          get().loadMessages(event.space_id),
        );
    }
  } else if (event.type.startsWith("conversation.") || event.type.startsWith("channel_category."))
    window.dispatchEvent(new CustomEvent("misty:space-conversation-event", { detail: event }));
  else if (event.type.startsWith("role.") || event.type.startsWith("roles.")) {
    spaceAgentsChanged(event.space_id);
    await coalescedReload(`roles:${event.space_id}`, () =>
      useSpaceRolesStore.getState().load(event.space_id),
    );
    await reloadSpacesSnapshot(get);
    void Promise.resolve(reloadSpaceConversations(event.space_id)).catch(() => undefined);
  } else if (event.type === "member.requested" || event.type === "member.request_decided")
    window.dispatchEvent(new CustomEvent("misty:space-join-request-event", { detail: event }));
  else if (
    event.type.startsWith("member.") ||
    event.type.startsWith("owner.") ||
    event.type.startsWith("space.")
  ) {
    applyAvatarDecoration(event, accountId, set);
    await reloadSpacesSnapshot(get);
    if (accountId !== scope.currentAccountId() || generation !== scope.accountGeneration()) return;
    if (!get().spaces.some((space) => space.id === event.space_id)) return;
    if (event.type.startsWith("member."))
      void Promise.resolve(reloadSpaceConversations(event.space_id)).catch(() => undefined);
    if (event.type.startsWith("member.") && event.payload.user_id === accountId)
      spaceAgentsChanged(event.space_id);
    try {
      await coalescedReload(`members:${event.space_id}`, () => get().loadMembers(event.space_id));
    } catch (error) {
      if (!accessErrors.isInaccessibleSpaceError(error)) throw error;
    }
  }
}

function readMarkerCaughtUp(
  get: () => SpacesStore,
  spaceId: string,
  conversationId: string,
  seq: unknown,
): boolean {
  if (typeof seq !== "number" || conversationId) return false;
  let newest = 0;
  for (const message of get().messagesBySpace[spaceId] ?? [])
    if (!message.thread_root_id && !message.local_delivery_state && message.seq > newest)
      newest = message.seq;
  return newest > 0 && seq >= newest;
}

function boundedApply(run: Promise<void>): Promise<void> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const bound = new Promise<never>((_, reject) => {
    timer = setTimeout(
      () => reject(new Error("A Space update took too long to apply.")),
      realtimeApplyBoundMs,
    );
  });
  return Promise.race([run, bound]).finally(() => clearTimeout(timer));
}

export function applyRealtimeEventSafely(
  event: SpaceEvent,
  accountId: string,
  get: () => SpacesStore,
  set: SpacesSet,
  scope: RealtimeScope,
  options: { quiet?: boolean } = {},
): void {
  if (!beginRealtimeEvent(accountId, event.id)) return;
  const finish = () => finishRealtimeEvent(accountId, event.id);
  void boundedApply(
    applyRealtimeEvent(event, accountId, get, set, scope, options.quiet === true),
  ).then(finish, (error) => {
    if (accessErrors.isInaccessibleSpaceError(error) || accountId !== scope.currentAccountId())
      return finish();
    set({ error: errorText(error) });
    void boundedApply(scope.resyncAfterFailure()).then(finish, finish);
  });
}
