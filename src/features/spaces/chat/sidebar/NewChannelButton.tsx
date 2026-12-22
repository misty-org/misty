import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { spaceCan } from "@/features/spaces/roles/use_space_roles";

export function useCanManageChannels(spaceId: string) {
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));
  const referenceOnly = useSpacesStore((state) => state.referenceOnly);
  const canManage = spaceCan(space, "channels.manage") || space?.role === "owner";
  return Boolean(space) && canManage && !referenceOnly;
}

export function useChannelCreation(spaceId: string) {
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));
  const referenceOnly = useSpacesStore((state) => state.referenceOnly);
  const live = Boolean(space) && !referenceOnly;
  const manage = live && spaceCan(space, "channels.manage");
  return {
    manage,
    single: live && spaceCan(space, "channels.create_single"),
    direct: live && spaceCan(space, "direct.start"),
  };
}

export function useCanCreateChannels(spaceId: string) {
  const can = useChannelCreation(spaceId);
  return can.manage || can.direct;
}
