import { channelAudience } from "@misty/live/spaces/channelAudience";
import {
  accessEntries,
  choiceOf,
  sameOverwrites,
  whoKey,
  withChoice,
  withoutEntry,
  type Who,
} from "@misty/live/spaces/channelAccess";
import type { SpaceConversation } from "@misty/live/spaces/conversationTypes";
import { channelPermissionGroups } from "@misty/live/spaces/rolePermissions";
import type { ChannelOverwrite } from "@misty/live/spaces/roleTypes";
import { roleRights, spaceCan } from "@misty/live/spaces/spaceRights";
import {
  ActionSheet,
  BottomSheet,
  Button,
  ButtonPair,
  EmptyState,
  FormBody,
  GroupRow,
  Icon,
  IconButton,
  OptionRow,
  PermissionRow,
  RoleDot,
  RowGroup,
  SearchField,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Trash2, UserPlus, Users } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { spaceApi, useSpaces, type SpaceRecord } from "@/state/spaceStore";
import { PlaceRuleRow } from "@/features/account/permissions/PlaceRuleRow";
import type { Pages } from "@/app/shell/pages";
import { MemberFace } from "./MemberFace";
import { SpacePage } from "./SpacePage";

/** What each role and person may do in one channel, where it differs from the Space. */
export function ChannelAccessScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "ChannelAccess">) {
  const { spaceId, id } = route.params;
  const { doing, problem, run } = useDoing();
  const find = (record: SpaceRecord) => record.conversations.find((item) => item.id === id);
  return (
    <SpacePage
      spaceId={spaceId}
      title="Channel access"
      named={(record) => {
        const title = find(record)?.title;
        return title && `Access to ${title}`;
      }}
      onBack={navigation.goBack}
      problem={problem}
    >
      {(record) => {
        const channel = find(record);
        if (!channel) return <EmptyState title="This channel was deleted" />;
        return (
          <AccessForm
            record={record}
            channel={channel}
            busy={Boolean(doing)}
            onSave={(next) =>
              run("save", () =>
                useSpaces.getState().change(() => spaceApi.setChannelOverwrites(spaceId, id, next)),
              )
            }
          />
        );
      }}
    </SpacePage>
  );
}

function AccessForm({
  record,
  channel,
  busy,
  onSave,
}: {
  record: SpaceRecord;
  channel: SpaceConversation;
  busy: boolean;
  onSave: (next: ChannelOverwrite[]) => Promise<boolean>;
}) {
  const { space, roles, members } = record;
  const { custom, everyone } = roleRights(space, roles, []);
  const editable = spaceCan(space, "channels.manage");
  const [staged, setStaged] = useState<ChannelOverwrite[]>();
  const [added, setAdded] = useState<Who[]>([]);
  const [picked, setPicked] = useState("");
  const [sheet, setSheet] = useState<"who" | "add">();
  const [query, setQuery] = useState("");
  const saved = channel.overwrites ?? [];
  const overwrites = staged ?? saved;
  const dirty = staged !== undefined && !sameOverwrites(staged, saved);
  const entries = accessEntries(
    overwrites,
    everyone?.id,
    custom.map((role) => role.id),
    added,
  );
  const who = entries.find((item) => whoKey(item) === picked) ?? entries[0];
  const seen = new Set(entries.map(whoKey));
  const others: Who[] = [
    ...custom.map((role): Who => ({ kind: "role", id: role.id })),
    ...members
      .filter((member) => member.role !== "owner")
      .map((member): Who => ({ kind: "person", id: member.user_id })),
  ].filter((item) => !seen.has(whoKey(item)));
  const all = (item: Who) => item.kind === "role" && item.id === everyone?.id;
  const nameOf = (item: Who) =>
    all(item)
      ? "Everyone"
      : item.kind === "role"
        ? (roles.find((role) => role.id === item.id)?.name ?? "Role")
        : (members.find((member) => member.user_id === item.id)?.name ?? "Someone");
  const markOf = (item: Who) =>
    all(item) ? (
      <Icon icon={Users} color="cream-muted" />
    ) : item.kind === "role" ? (
      <RoleDot color={roles.find((role) => role.id === item.id)?.color} />
    ) : (
      <MemberFace id={item.id} name={nameOf(item)} />
    );
  const reset = () => {
    setStaged(undefined);
    setAdded([]);
  };
  if (!who) return <EmptyState title="This Space has no roles" />;
  return (
    <>
      <FormBody
        contentStyle={{ paddingTop: 12, paddingBottom: 18, gap: 12 }}
        footClassName="px-3"
        foot={
          dirty ? (
            <ButtonPair>
              <Button size="lg" variant="quiet" label="Discard" disabled={busy} onPress={reset} />
              <Button
                size="lg"
                variant="primary"
                label="Save"
                busy={busy}
                onPress={() => void onSave(overwrites).then((done) => done && reset())}
              />
            </ButtonPair>
          ) : undefined
        }
      >
        <View className="flex-row items-center gap-1 pr-3">
          <View className="min-w-0 flex-1">
            <RowGroup>
              <GroupRow
                face={markOf(who)}
                label={nameOf(who)}
                value={`#${channel.title}`}
                onPress={() => setSheet("who")}
              />
            </RowGroup>
          </View>
          {editable && !all(who) ? (
            <IconButton
              label={`Remove ${nameOf(who)}`}
              icon={Trash2}
              onPress={() => {
                setAdded((now) => now.filter((item) => whoKey(item) !== whoKey(who)));
                setStaged(withoutEntry(overwrites, who));
                setPicked("");
              }}
            />
          ) : null}
          {editable && others.length ? (
            <IconButton
              label="Add a role or person"
              icon={UserPlus}
              onPress={() => {
                setQuery("");
                setSheet("add");
              }}
            />
          ) : null}
        </View>
        {channelPermissionGroups(channel.kind === "voice" ? "voice" : "text").map((group) => (
          <View key={group.title}>
            <SectionHeading title={group.title} />
            <RowGroup>
              {group.permissions.map(({ permission, label }) => (
                <PermissionRow
                  key={permission}
                  label={label}
                  value={choiceOf(overwrites, who, permission)}
                  disabled={!editable}
                  onChange={(value) => setStaged(withChoice(overwrites, who, permission, value))}
                />
              ))}
            </RowGroup>
          </View>
        ))}
        {channelAudience(channel) === "space" ? (
          <PlaceRuleRow spaceId={space.id} kind="channel" placeId={channel.id} />
        ) : null}
      </FormBody>
      <ActionSheet
        open={sheet === "who"}
        onClose={() => setSheet(undefined)}
        label="Access for"
        rows={entries.map((item) => ({
          label: nameOf(item),
          selected: whoKey(item) === whoKey(who),
          onPress: () => setPicked(whoKey(item)),
        }))}
      />
      <BottomSheet
        full
        open={sheet === "add"}
        onClose={() => setSheet(undefined)}
        title="Add a role or person"
      >
        <SearchField
          label="Search roles and people"
          value={query}
          onChangeText={setQuery}
          className="mx-3 mb-2"
        />
        {others
          .filter((item) => nameOf(item).toLowerCase().includes(query.trim().toLowerCase()))
          .map((item) => (
            <OptionRow
              key={whoKey(item)}
              mark={markOf(item)}
              label={nameOf(item)}
              onPress={() => {
                setAdded((now) => [...now, item]);
                setPicked(whoKey(item));
                setSheet(undefined);
              }}
            />
          ))}
        {others.some((item) =>
          nameOf(item).toLowerCase().includes(query.trim().toLowerCase()),
        ) ? null : (
          <Text tone="muted" className="px-6 pt-8 text-center">
            No one matches
          </Text>
        )}
      </BottomSheet>
    </>
  );
}
