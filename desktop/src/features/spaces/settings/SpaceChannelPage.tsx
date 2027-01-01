import { Plus } from "lucide-react";
import { useState, type ReactNode } from "react";
import {
  Button,
  ChoiceGroup,
  PaneLoading,
  PermissionChoice,
  RoleDot,
  RowGroupStack,
  SearchablePicker,
  SettingsRow,
  SettingsSection,
  type ChoiceGroupOption,
  type PermissionChoiceValue,
} from "@misty-ui/desktop";
import type {
  ChannelOverwrite,
  SpaceConversation,
  SpacePermission,
} from "@features/spaces/api/dto/entities";
import { useSettingsDraftEntry } from "@features/spaces/components/SettingsDrafts";
import { channelPermissionGroups } from "@misty/live/spaces/rolePermissions";
import {
  accessEntries,
  choiceOf,
  sameOverwrites,
  whoKey,
  withChoice,
  withoutEntry,
  type Who,
} from "@misty/live/spaces/channelAccess";
import { PlaceRules } from "@features/spaces/permissions";
import type { SpaceRolesState } from "./RolesPage";

export function SpaceChannelPage(props: {
  channel: SpaceConversation;
  state: SpaceRolesState;
  editable: boolean;
  onSave: (conversation: SpaceConversation, next: ChannelOverwrite[]) => Promise<unknown>;
  bar?: (controls: { start?: ReactNode; actions?: ReactNode }) => ReactNode;
}) {
  const { channel, state } = props;
  const everyoneId = state.everyone?.id;
  const members = state.members ?? [];
  const roles = state.roles ?? [];
  const [stagedOverwrites, setStagedOverwrites] = useState<ChannelOverwrite[] | null>(null);
  const [added, setAdded] = useState<Who[]>([]);
  const [selectedKey, setSelectedKey] = useState<string>(
    everyoneId ? whoKey({ kind: "role", id: everyoneId }) : "",
  );

  const savedOverwrites = channel.overwrites ?? [];
  const overwrites = stagedOverwrites ?? savedOverwrites;
  const dirty = stagedOverwrites !== null && !sameOverwrites(stagedOverwrites, savedOverwrites);

  useSettingsDraftEntry(
    `channel-${channel.id}`,
    dirty
      ? {
          save: async () => {
            await props.onSave(channel, overwrites);
            setStagedOverwrites(null);
            setAdded([]);
          },
          discard: () => {
            setStagedOverwrites(null);
            setAdded([]);
          },
        }
      : null,
  );

  const groups = channelPermissionGroups(channel.kind === "voice" ? "voice" : "text");

  const entries = accessEntries(
    overwrites,
    everyoneId,
    state.custom.map((role) => role.id),
    added,
  );
  const seen = new Set(entries.map(whoKey));

  const activeWho = entries.find((item) => whoKey(item) === selectedKey) ?? entries[0];
  const activeKey = activeWho ? whoKey(activeWho) : "";
  const isEveryoneSelected = Boolean(
    activeWho && activeWho.kind === "role" && activeWho.id === everyoneId,
  );

  const nameOf = (who: Who) =>
    who.kind === "role"
      ? who.id === everyoneId
        ? "Everyone"
        : (roles.find((role) => role.id === who.id)?.name ?? "Role")
      : (members.find((member) => member.user_id === who.id)?.name ?? "Someone");

  const colorOf = (who: Who) =>
    who.kind === "role" && who.id !== everyoneId
      ? (roles.find((role) => role.id === who.id)?.color ?? "")
      : "";

  const options = [
    ...state.custom
      .filter((role) => !seen.has(whoKey({ kind: "role", id: role.id })))
      .map((role) => ({ value: `role:${role.id}`, label: role.name })),
    ...members
      .filter(
        (member) =>
          member.role !== "owner" && !seen.has(whoKey({ kind: "person", id: member.user_id })),
      )
      .map((member) => ({ value: `person:${member.user_id}`, label: member.name })),
  ];

  const choiceOptions: ChoiceGroupOption<string>[] = entries.map((who) => {
    const color = colorOf(who);
    return {
      value: whoKey(who),
      label: nameOf(who),
      icon: color ? <RoleDot color={color} /> : undefined,
    };
  });

  const setChoice = (who: Who, permission: SpacePermission, value: PermissionChoiceValue) => {
    setStagedOverwrites(withChoice(overwrites, who, permission, value));
  };

  const removeSelected = () => {
    if (!activeWho || isEveryoneSelected) return;
    setAdded((current) => current.filter((item) => whoKey(item) !== activeKey));
    setStagedOverwrites(withoutEntry(overwrites, activeWho));
    if (everyoneId) setSelectedKey(whoKey({ kind: "role", id: everyoneId }));
  };

  if (!state.roles) return <PaneLoading label="Loading roles" inline />;

  return (
    <>
      {props.bar?.({
        start: choiceOptions.length ? (
          <ChoiceGroup
            label="Channel access entries"
            track="bare"
            value={activeKey}
            options={choiceOptions}
            onChange={setSelectedKey}
          />
        ) : undefined,
        actions: props.editable ? (
          <>
            {!isEveryoneSelected && activeWho ? (
              <Button variant="quiet" onClick={removeSelected}>
                Remove
              </Button>
            ) : null}
            {options.length ? (
              <SearchablePicker
                label="Add a role or person"
                icon={Plus}
                variant="secondary"
                placeholder="Add"
                options={options}
                value={null}
                searchLabel="Search roles and people"
                emptyLabel="No one matches"
                align="end"
                onPick={(value) => {
                  const [kind, id] = value.split(":") as ["role" | "person", string];
                  const next: Who = { kind, id };
                  setAdded((current) => [...current, next]);
                  setSelectedKey(whoKey(next));
                }}
              />
            ) : null}
          </>
        ) : undefined,
      })}
      {activeWho ? (
        <RowGroupStack>
          {groups.map((group) => (
            <SettingsSection key={group.title} title={group.title}>
              {group.permissions.map((info) => (
                <SettingsRow key={info.permission} label={info.label}>
                  <PermissionChoice
                    label={`${info.label} for ${nameOf(activeWho)}`}
                    value={choiceOf(overwrites, activeWho, info.permission)}
                    disabled={!props.editable}
                    onChange={(value) => setChoice(activeWho, info.permission, value)}
                  />
                </SettingsRow>
              ))}
            </SettingsSection>
          ))}
          <PlaceRules spaceId={channel.space_id} kind="channel" placeId={channel.id} />
        </RowGroupStack>
      ) : null}
    </>
  );
}
