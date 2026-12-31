import type { ReactNode } from "react";
import { Button, Surface, Text } from "@misty-ui/desktop";
import { usePreviewRoleId, useRolePreviewStore } from "@/features/spaces/roles/rolePreviewStore";
import { useSpaceRoles } from "@/features/spaces/roles/useSpaceRoles";
import { SpaceSetupCards } from "@/features/spaces/components/SpaceSetupCards";
import { SpaceWelcomeBanner } from "./components/SpaceWelcomeBanner";
import { ChannelLinksBar } from "./components/ChannelLinksBar";

export function SpaceChatBanners(props: {
  spaceId: string;
  conversationId: string;
  isDirect: boolean;
  panel: boolean;
  channelTopic: string;
  canWrite: boolean;
  canManageChannel: boolean;
  isOwner: boolean;
  showInvitation: boolean;
  dmNotice?: ReactNode;
  callBanner?: ReactNode;
}) {
  const previewRoleId = usePreviewRoleId(props.spaceId);
  const allRoles = useSpaceRoles(previewRoleId ? props.spaceId : "");
  const previewRole = previewRoleId
    ? allRoles?.find((item) => item.id === previewRoleId)
    : undefined;

  return (
    <>
      {previewRole ? (
        <Surface tone="card" className="border-b border-edge-faint px-4 py-2">
          <div className="flex items-center justify-between gap-2">
            <Text size="meta" weight="medium" tone="bright">
              {`Viewing Space as ${previewRole.icon ? `${previewRole.icon} ` : ""}${previewRole.is_default ? "Everyone" : previewRole.name}`}
            </Text>
            <Button
              type="button"
              variant="secondary"
              size="sm"
              onClick={() => useRolePreviewStore.getState().exitPreview(props.spaceId)}
            >
              Exit preview
            </Button>
          </div>
        </Surface>
      ) : null}
      {!props.isDirect && !props.panel ? (
        <ChannelLinksBar
          spaceId={props.spaceId}
          conversationId={props.conversationId}
          topic={props.channelTopic}
          canWrite={props.canWrite}
          canManage={props.canManageChannel}
        />
      ) : null}
      {props.dmNotice ?? null}
      {props.callBanner ?? null}
      {!props.conversationId && !props.isDirect ? (
        <>
          <SpaceSetupCards
            spaceId={props.spaceId}
            isOwner={props.isOwner}
            showInvitation={props.showInvitation}
            dismissible
          />
          {!props.panel ? <SpaceWelcomeBanner spaceId={props.spaceId} /> : null}
        </>
      ) : null}
    </>
  );
}
