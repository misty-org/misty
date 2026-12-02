import { useUserStore } from "@/features/account/core";
import { spacesAPI } from "@/features/spaces/api/api";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { windowSpace } from "@/features/spaces/routes/default_space";
import { handoffBody } from "./space_posts";

export const handoffGateway = {
  sharedWindowSpace(): { id: string; name: string } | undefined {
    const space = windowSpace(useSpacesStore.getState().spaces);
    return space?.is_shared && space.member_count > 1
      ? { id: space.id, name: space.name }
      : undefined;
  },
  async otherMembers(spaceId: string): Promise<{ userId: string; name: string }[]> {
    const me = useUserStore.getState().me?.id;
    const { members } = await spacesAPI.members(spaceId);
    return members
      .filter((member) => member.user_id !== me)
      .map((member) => ({ userId: member.user_id, name: member.name || member.email }));
  },
  async sendHandoff(_spaceId: string, userId: string, text: string): Promise<void> {
    const dm = await spacesAPI.openDirectMessage(userId);
    await spacesAPI.sendMessage(dm.id, [{ type: "text", text: handoffBody(text) }]);
  },
};
