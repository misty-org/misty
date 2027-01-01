import { channelAudience } from "@misty/live/spaces/channelAudience";
import {
  readAllowedRoles,
  toggledRole,
  type RoleAccess,
} from "@misty/live/spaces/channelRoleAccess";
import type { ChannelKind } from "@misty/live/spaces/conversationTypes";
import {
  allowedModes,
  channelNameLimit,
  channelProblem,
  saveChannel,
  type ChannelDraft,
  type ChannelMode,
} from "@misty/live/spaces/saveChannel";
import { roleRights, spaceCan } from "@misty/live/spaces/spaceRights";
import {
  ActionSheet,
  Button,
  ButtonPair,
  EmptyState,
  Field,
  FormBody,
  GroupRow,
  Notice,
  OptionRow,
  RoleDot,
  RowGroup,
  SectionHeading,
  ChoiceGroup,
  SwitchRow,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Folder } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { me } from "@/state/chatStore";
import { spaceApi, useSpaces, type SpaceRecord } from "@/state/spaceStore";
import { PlaceRuleRow } from "@/features/account/permissions/PlaceRuleRow";
import type { Pages } from "@/app/shell/pages";
import { MemberFace } from "./MemberFace";
import { SpacePage } from "./SpacePage";

/** Makes a channel, or changes one's name, place and who can see it. */
export function ChannelEditorScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "ChannelEditor">) {
  const { spaceId, id, categoryId } = route.params;
  return (
    <SpacePage
      spaceId={spaceId}
      title={id ? "Edit channel" : "New channel"}
      onBack={navigation.goBack}
    >
      {(record) => {
        const channel = record.conversations.find((item) => item.id === id);
        if (id && !channel) return <EmptyState title="This channel was deleted" />;
        return (
          <ChannelForm
            record={record}
            id={id}
            categoryId={categoryId}
            onCancel={navigation.goBack}
            onSaved={(saved, kind) => {
              if (id || kind === "voice") navigation.goBack();
              else navigation.replace("Chat", { id: saved });
            }}
          />
        );
      }}
    </SpacePage>
  );
}

const kinds = [
  { value: "text", label: "Text" },
  { value: "voice", label: "Voice" },
] as const;
const talks: { value: ChannelMode; label: string }[] = [
  { value: "group", label: "Group" },
  { value: "direct", label: "Direct" },
  { value: "space_group", label: "Private group" },
];

function ChannelForm({
  record,
  id,
  categoryId,
  onCancel,
  onSaved,
}: {
  record: SpaceRecord;
  id?: string;
  categoryId?: string;
  onCancel: () => void;
  onSaved: (id: string, kind: ChannelKind) => void;
}) {
  const { space, roles, members, conversations, categories } = record;
  const channel = conversations.find((item) => item.id === id);
  const { custom, everyone } = roleRights(space, roles, []);
  const modes = allowedModes({
    manage: spaceCan(space, "channels.manage"),
    direct: spaceCan(space, "direct.start"),
  });
  const [draft, setDraft] = useState<ChannelDraft>(() => ({
    title: channel?.title ?? "",
    mode: channel?.kind === "voice" ? "voice" : channel ? "group" : (modes[0] ?? "group"),
    people: [],
    categoryId: channel?.category_id ?? categoryId ?? "",
    access: readAllowedRoles(channel, everyone?.id ?? "", custom),
  }));
  const [wrong, setWrong] = useState<ReturnType<typeof channelProblem>>();
  const [placing, setPlacing] = useState(false);
  const { doing, problem, run } = useDoing();
  const edit = (next: Partial<ChannelDraft>) => {
    setDraft((now) => ({ ...now, ...next }));
    setWrong(undefined);
  };
  const kind = draft.mode === "voice" ? "voice" : "text";
  const offered = kinds.filter((item) =>
    modes.some((mode) => (mode === "voice") === (item.value === "voice")),
  );
  const kindTalks = talks.filter((item) => kind === "text" && modes.includes(item.value));
  const direct = draft.mode === "direct";
  const group = draft.mode === "space_group";
  const shared = channel ? channelAudience(channel) === "space" : !direct && !group;
  const setAccess = (access: RoleAccess) => edit({ access });
  const save = () => {
    const missing = channelProblem(draft, Boolean(channel));
    setWrong(missing);
    if (missing) return;
    void run("save", async () => {
      const saved = await useSpaces
        .getState()
        .change(() =>
          saveChannel(
            spaceApi,
            draft,
            { id: space.id, personal: false, conversations, categories, roles, me },
            channel,
          ),
        );
      onSaved(saved.id, saved.kind);
    });
  };
  if (!channel && !modes.length)
    return <EmptyState title="You can’t make channels in this Space" />;
  return (
    <>
      <FormBody
        contentStyle={{ paddingTop: 14, paddingBottom: 18, gap: 16 }}
        footClassName="px-3"
        foot={
          <>
            {problem ? <Notice tone="error" message={problem} /> : null}
            <ButtonPair>
              <Button
                size="lg"
                variant="quiet"
                label="Cancel"
                disabled={Boolean(doing)}
                onPress={onCancel}
              />
              <Button
                size="lg"
                variant="primary"
                label={channel ? "Save" : direct || group ? "Start" : "Create"}
                busy={Boolean(doing)}
                onPress={save}
              />
            </ButtonPair>
          </>
        }
      >
        {!channel && offered.length > 1 ? (
          <View className="px-4">
            <ChoiceGroup
              label="Channel type"
              value={kind}
              options={offered}
              onChange={(next) =>
                edit({
                  mode:
                    next === "voice"
                      ? "voice"
                      : (modes.find((mode) => mode !== "voice") ?? "group"),
                })
              }
            />
          </View>
        ) : null}
        {!channel && kindTalks.length > 1 ? (
          <View className="px-4">
            <ChoiceGroup
              label="Who talks in it"
              value={draft.mode}
              options={kindTalks}
              onChange={(mode) =>
                edit({ mode, people: mode === "direct" ? draft.people.slice(0, 1) : draft.people })
              }
            />
          </View>
        ) : null}
        {direct ? null : (
          <View className="px-3">
            <Field
              label={group ? "Group name (optional)" : "Name"}
              value={draft.title}
              onChangeText={(title) => edit({ title })}
              maxLength={channelNameLimit}
              placeholder={kind === "voice" ? "Lounge" : group ? undefined : "general"}
              error={wrong?.title}
              autoCapitalize="none"
              returnKeyType="done"
            />
          </View>
        )}
        {categories.length ? (
          <RowGroup>
            <GroupRow
              icon={Folder}
              label="Category"
              value={categories.find((item) => item.id === draft.categoryId)?.name ?? "None"}
              onPress={() => setPlacing(true)}
            />
          </RowGroup>
        ) : null}
        {!channel && (direct || group) ? (
          <View>
            <SectionHeading title="People in this Space" />
            {wrong?.people ? (
              <Text size="meta" tone="danger" className="px-4 pb-1">
                {wrong.people}
              </Text>
            ) : null}
            {members.length > 1 ? (
              members
                .filter((member) => member.user_id !== me)
                .map(({ user_id, name }) => {
                  const picked = draft.people.includes(user_id);
                  return (
                    <OptionRow
                      key={user_id}
                      many={group}
                      mark={<MemberFace id={user_id} name={name} />}
                      label={name}
                      selected={picked}
                      onPress={() =>
                        edit({
                          people: direct
                            ? [user_id]
                            : picked
                              ? draft.people.filter((each) => each !== user_id)
                              : [...draft.people, user_id],
                        })
                      }
                    />
                  );
                })
            ) : (
              <Text tone="muted" className="px-4 py-1">
                No other members in this Space.
              </Text>
            )}
          </View>
        ) : null}
        {everyone && shared ? (
          <View>
            <SectionHeading title="Who can see it" />
            <RowGroup
              note={
                draft.access.everyone
                  ? undefined
                  : "The owner, administrators and you always see it."
              }
            >
              <SwitchRow
                label="Everyone"
                on={draft.access.everyone}
                onChange={(on) =>
                  setAccess({ everyone: on, roleIds: on ? [] : draft.access.roleIds })
                }
              />
              {custom.map((role) => (
                <SwitchRow
                  key={role.id}
                  face={<RoleDot color={role.color} />}
                  label={role.name}
                  on={draft.access.everyone || draft.access.roleIds.includes(role.id)}
                  disabled={draft.access.everyone}
                  onChange={(on) => setAccess(toggledRole(draft.access, role.id, on))}
                />
              ))}
            </RowGroup>
          </View>
        ) : null}
        {channel && shared && draft.access.everyone ? (
          <PlaceRuleRow spaceId={space.id} kind="channel" placeId={channel.id} />
        ) : null}
      </FormBody>
      <ActionSheet
        open={placing}
        onClose={() => setPlacing(false)}
        label="Category"
        rows={[
          {
            label: "No category",
            selected: !draft.categoryId,
            onPress: () => edit({ categoryId: "" }),
          },
          ...categories.map((item) => ({
            label: item.name,
            selected: item.id === draft.categoryId,
            onPress: () => edit({ categoryId: item.id }),
          })),
        ]}
      />
    </>
  );
}
