import { isPrivate } from "@misty/live/spaces/channelAccess";
import { channelAudience } from "@misty/live/spaces/channelAudience";
import { channelLayout } from "@misty/live/spaces/channelLayout";
import type { SpaceRoleDef } from "@misty/live/spaces/roleTypes";
import { movedRole, peopleWithRole, roleRights, spaceCan } from "@misty/live/spaces/spaceRights";
import {
  ActionSheet,
  GroupRow,
  IconButton,
  RoleDot,
  RowGroup,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { ArrowDown, ArrowUp, ArrowUpDown, Hash, Plus, Users, Volume2 } from "lucide-react-native";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useDoing } from "@/state/asked";
import { me } from "@/state/chatStore";
import { spaceApi, useSpaces } from "@/state/spaceStore";
import type { Pages } from "@/app/shell/pages";
import { SpacePage } from "./SpacePage";

/** A Space's roles, the highest first, and which of its channels are private. */
export function SpaceRolesScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "SpaceRoles">) {
  const { id } = route.params;
  const { change } = useSpaces.getState();
  const { bottom } = useSafeAreaInsets();
  const { doing, problem, run } = useDoing();
  const [moving, setMoving] = useState<SpaceRoleDef>();
  const [choosing, setChoosing] = useState(false);
  return (
    <SpacePage
      spaceId={id}
      title="Roles and channels"
      onBack={navigation.goBack}
      problem={problem}
      actions={({ space }) =>
        spaceCan(space, "roles.manage") ? (
          <IconButton
            label="New role"
            icon={Plus}
            disabled={Boolean(doing)}
            onPress={() =>
              void run("new", async () => {
                const made = await change(() => spaceApi.createRole(id, { name: "New role" }));
                navigation.navigate("SpaceRole", { spaceId: id, roleId: made.id });
              })
            }
          />
        ) : null
      }
    >
      {({ space, members, roles, conversations, categories }) => {
        const { custom, everyone, editable } = roleRights(
          space,
          roles,
          members.find((item) => item.user_id === me)?.role_ids,
        );
        const layout = channelLayout(
          conversations.filter((item) => channelAudience(item) === "space"),
          categories,
        );
        const channels = [...layout.loose, ...layout.categories.flatMap((group) => group.channels)];
        const move = (role: SpaceRoleDef, by: -1 | 1) => {
          const order = movedRole(custom, role.id, by);
          if (order) void run(role.id, () => change(() => spaceApi.reorderRoles(id, order)));
        };
        const sorts = custom.length > 1;
        const at = custom.findIndex((role) => role.id === moving?.id);
        return (
          <>
            <ScrollView
              className="flex-1"
              contentContainerClassName="gap-3 pt-1"
              contentContainerStyle={{ paddingBottom: bottom + 18 }}
            >
              <View>
                <SectionHeading title="Roles" count={custom.length} />
                <RowGroup
                  note={
                    sorts
                      ? "Someone with several roles has the name color of the highest. A role can only change those below it."
                      : undefined
                  }
                >
                  {custom.map((role) => (
                    <View key={role.id} className="flex-row items-center">
                      <View className="min-w-0 flex-1">
                        <GroupRow
                          face={<RoleDot color={role.color} />}
                          label={role.name}
                          value={String(peopleWithRole(members, role.id).length)}
                          busy={doing === role.id}
                          onPress={() =>
                            navigation.navigate("SpaceRole", { spaceId: id, roleId: role.id })
                          }
                        />
                      </View>
                      {sorts && editable(role) ? (
                        <IconButton
                          label={`Move ${role.name}`}
                          icon={ArrowUpDown}
                          disabled={Boolean(doing)}
                          onPress={() => {
                            setMoving(role);
                            setChoosing(true);
                          }}
                        />
                      ) : null}
                    </View>
                  ))}
                  {everyone ? (
                    <GroupRow
                      icon={Users}
                      label="Everyone"
                      value={String(members.length)}
                      onPress={() =>
                        navigation.navigate("SpaceRole", { spaceId: id, roleId: everyone.id })
                      }
                    />
                  ) : null}
                </RowGroup>
              </View>
              {spaceCan(space, "channels.manage") ? (
                <View>
                  <SectionHeading title="Channel access" />
                  {channels.length ? (
                    <RowGroup>
                      {channels.map((channel) => (
                        <GroupRow
                          key={channel.id}
                          icon={channel.kind === "voice" ? Volume2 : Hash}
                          label={channel.title}
                          value={
                            everyone && isPrivate(channel, everyone.id) ? "Private" : "Everyone"
                          }
                          onPress={() =>
                            navigation.navigate("ChannelAccess", { spaceId: id, id: channel.id })
                          }
                        />
                      ))}
                    </RowGroup>
                  ) : (
                    <Text tone="muted" className="px-4 py-1">
                      No channels besides the one everyone has
                    </Text>
                  )}
                </View>
              ) : null}
            </ScrollView>
            <ActionSheet
              open={choosing}
              onClose={() => setChoosing(false)}
              label={moving?.name ?? "Role"}
              rows={
                moving
                  ? [
                      ...(at > 0 && editable(custom[at - 1]!)
                        ? [{ label: "Move up", icon: ArrowUp, onPress: () => move(moving, -1) }]
                        : []),
                      ...(at >= 0 && at < custom.length - 1
                        ? [{ label: "Move down", icon: ArrowDown, onPress: () => move(moving, 1) }]
                        : []),
                    ]
                  : []
              }
            />
          </>
        );
      }}
    </SpacePage>
  );
}
