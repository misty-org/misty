import { peopleWithRole } from "@misty/work/spaces/spaceRights";
import { GripVertical, Lock, Plus } from "lucide-react";
import {
  NavList,
  NavRow,
  NavRowLabel,
  PaneLoading,
  RoleDot,
  SectionHeading,
  Text,
  spaceIcons,
} from "@misty-ui/desktop";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { isPrivate } from "@misty/work/spaces/channelAccess";
import type { useSpaceRolesState } from "./RolesPage";

export function SpaceSettingsRolesAndChannelsNav(props: {
  rolesState: ReturnType<typeof useSpaceRolesState>;
  canChannels: boolean;
  orderedChannels: SpaceConversation[];
  resolvedKind: string;
  resolvedId?: string;
  roleReorder: Record<string, unknown>;
  onCreateRole: () => void;
  onSelectRole: (id: string) => void;
  onSelectChannel: (id: string) => void;
}) {
  const { rolesState, canChannels, orderedChannels, resolvedKind, resolvedId, roleReorder } = props;
  return (
    <>
      {rolesState.canRoles ? (
        <div>
          <SectionHeading
            title="Roles"
            action={{
              label: "New role",
              icon: Plus,
              onSelect: props.onCreateRole,
            }}
          />
          {!rolesState.roles ? (
            <PaneLoading label="Loading roles" inline />
          ) : (
            <NavList>
              <div {...roleReorder} className="flex flex-col gap-0.5">
                {rolesState.custom.map((item) => {
                  const canEdit = rolesState.editable(item);
                  return (
                    <div key={item.id} data-reorder-item={canEdit ? item.id : undefined}>
                      <NavRow
                        compact
                        tone="page"
                        current={resolvedKind === "role" && resolvedId === item.id}
                        data-reorder-handle={canEdit ? "" : undefined}
                        data-reorder-preview={canEdit ? "" : undefined}
                        onClick={() => props.onSelectRole(item.id)}
                      >
                        {canEdit ? (
                          <Text
                            bare
                            tone="muted"
                            className="flex shrink-0 cursor-grab opacity-60 active:cursor-grabbing"
                          >
                            <GripVertical aria-hidden className="size-(--ui-icon-detail)" />
                          </Text>
                        ) : null}
                        <RoleDot color={item.color} />
                        {item.icon ? <span aria-hidden="true">{item.icon}</span> : null}
                        <NavRowLabel className="flex-1">{item.name}</NavRowLabel>
                        <Text bare size="meta" tone="muted">
                          {peopleWithRole(rolesState.members, item.id).length}
                        </Text>
                      </NavRow>
                    </div>
                  );
                })}
              </div>
              {rolesState.everyone ? (
                <NavRow
                  compact
                  tone="page"
                  current={resolvedKind === "role" && resolvedId === rolesState.everyone.id}
                  onClick={() => props.onSelectRole(rolesState.everyone!.id)}
                >
                  <RoleDot color="" />
                  <NavRowLabel className="flex-1">Everyone</NavRowLabel>
                  <Text bare size="meta" tone="muted">
                    {rolesState.members?.length ?? ""}
                  </Text>
                </NavRow>
              ) : null}
            </NavList>
          )}
        </div>
      ) : null}

      {canChannels && orderedChannels.length ? (
        <div>
          <SectionHeading title="Channels" />
          <NavList>
            {orderedChannels.map((item) => {
              const Glyph = item.kind === "voice" ? spaceIcons.voice : spaceIcons.channel;
              return (
                <NavRow
                  key={item.id}
                  compact
                  tone="page"
                  current={resolvedKind === "channel" && resolvedId === item.id}
                  onClick={() => props.onSelectChannel(item.id)}
                >
                  <Glyph aria-hidden="true" />
                  <NavRowLabel className="flex-1">{item.title}</NavRowLabel>
                  {isPrivate(item, rolesState.everyone?.id) ? (
                    <Text bare tone="muted">
                      <Lock aria-label="Private" />
                    </Text>
                  ) : null}
                </NavRow>
              );
            })}
          </NavList>
        </div>
      ) : null}
    </>
  );
}
