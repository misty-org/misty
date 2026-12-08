import { create } from "zustand";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceRoleDef } from "@/features/spaces/api/dto/entities";

interface SpaceRolesState {
  bySpace: Record<string, SpaceRoleDef[]>;
  load(spaceId: string): Promise<void>;
  set(spaceId: string, roles: SpaceRoleDef[]): void;
}

const byPosition = (roles: SpaceRoleDef[]) =>
  [...roles].sort((left, right) => right.position - left.position);

const reads = new Map<string, Promise<void>>();

export const useSpaceRolesStore = create<SpaceRolesState>((set, get) => ({
  bySpace: {},
  load(spaceId) {
    const running = reads.get(spaceId);
    if (running) return running;
    const read = Promise.resolve()
      .then(() => spacesAPI.roles(spaceId))
      .then((roles) => get().set(spaceId, roles))
      .finally(() => reads.delete(spaceId));
    reads.set(spaceId, read);
    return read;
  },
  set(spaceId, roles) {
    set((state) => ({ bySpace: { ...state.bySpace, [spaceId]: byPosition(roles) } }));
  },
}));
