import { spacesAPI } from "@/features/spaces/api/api";
import { errorText } from "@/shared/lib/format";
import { isJoinPending } from "@/features/spaces/settings/space_security";
import type { SpacesStore } from "./spaces_store_types";
type SpacesSet = (
  partial: Partial<SpacesStore> | ((state: SpacesStore) => Partial<SpacesStore>),
) => void;

export function createSpaceLifecycleActions(
  set: SpacesSet,
  get: () => SpacesStore,
): Pick<
  SpacesStore,
  | "createSpace"
  | "renameSpace"
  | "setTrashRetention"
  | "invite"
  | "respondInvite"
  | "removeMember"
  | "leaveSpace"
  | "transferOwner"
  | "deleteSpace"
> {
  return {
    createSpace: async (request) => {
      set({ error: null });
      try {
        const result = await spacesAPI.create(request);
        await get().load({ force: true });
        return result;
      } catch (error) {
        set({ error: errorText(error) });
        throw error;
      }
    },

    renameSpace: async (spaceId, name) => {
      set({ error: null });
      try {
        const space = await spacesAPI.rename(spaceId, name);
        set((state) => ({
          spaces: state.spaces.map((item) => (item.id === spaceId ? space : item)),
        }));
        return space;
      } catch (error) {
        set({ error: errorText(error) });
        throw error;
      }
    },

    setTrashRetention: async (spaceId, days) => {
      set({ error: null });
      try {
        const space = await spacesAPI.setTrashRetention(spaceId, days);
        set((state) => ({
          spaces: state.spaces.map((item) => (item.id === spaceId ? space : item)),
        }));
        return space;
      } catch (error) {
        set({ error: errorText(error) });
        throw error;
      }
    },

    invite: async (spaceId, email) => {
      set({ error: null });
      try {
        const invitation = await spacesAPI.invite(spaceId, email);
        await Promise.all([get().loadMembers(spaceId), get().load({ force: true })]);
        return invitation.link ?? "";
      } catch (error) {
        set({ error: errorText(error) });
        throw error;
      }
    },

    respondInvite: async (inviteId, accept) => {
      set({ error: null });
      try {
        const answer: unknown = await spacesAPI.respondInvite(inviteId, accept);
        await get().load({ force: true });
        return !accept ? "declined" : isJoinPending(answer) ? "pending" : "joined";
      } catch (error) {
        set({ error: errorText(error) });
        throw error;
      }
    },

    removeMember: async (spaceId, userId) => {
      set({ error: null });
      try {
        await spacesAPI.removeMember(spaceId, userId);
        await Promise.all([get().loadMembers(spaceId), get().load({ force: true })]);
      } catch (error) {
        set({ error: errorText(error) });
        throw error;
      }
    },

    leaveSpace: async (spaceId, beforeDrop) => {
      set({ error: null });
      try {
        await spacesAPI.leave(spaceId);
        beforeDrop?.();
        set((state) => ({
          spaces: state.spaces.filter((space) => space.id !== spaceId),
        }));
        await get().load({ force: true });
      } catch (error) {
        set({ error: errorText(error) });
        throw error;
      }
    },

    transferOwner: async (spaceId, userId) => {
      set({ error: null });
      try {
        await spacesAPI.transfer(spaceId, userId);
        await Promise.all([get().loadMembers(spaceId), get().load({ force: true })]);
      } catch (error) {
        set({ error: errorText(error) });
        throw error;
      }
    },

    deleteSpace: async (spaceId, confirmation, beforeDrop) => {
      set({ error: null });
      try {
        await spacesAPI.delete(spaceId, confirmation);
        beforeDrop?.();
        set((state) => {
          const spaces = state.spaces.filter((space) => space.id !== spaceId);
          const messagesBySpace = { ...state.messagesBySpace };
          delete messagesBySpace[spaceId];
          const membersBySpace = { ...state.membersBySpace };
          delete membersBySpace[spaceId];
          return { spaces, messagesBySpace, membersBySpace };
        });
        await get().load({ force: true });
      } catch (error) {
        set({ error: errorText(error) });
        throw error;
      }
    },
  };
}
