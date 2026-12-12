import { UserPlus } from "lucide-react";
import type { ReactNode } from "react";
import {
  PermissionChoice,
  RoleDot,
  SearchablePicker,
  SettingsRow,
  SettingsSection,
  type PermissionChoiceValue,
} from "@misty/ui";
import type {
  ChannelOverwrite,
  SpaceMember,
  SpaceRoleDef,
} from "@/features/spaces/api/dto/entities";
import { choiceOf, withChoice, type Who } from "@/features/spaces/roles/channel_access";

export interface ShareAccess {
  overwrites: ChannelOverwrite[];
  people: string[];
}

export const noShareAccess: ShareAccess = { overwrites: [], people: [] };

export function shareOverwrites(access: ShareAccess, everyoneId: string, me?: string) {
  const everyone = { kind: "role", id: everyoneId } as const;
  if (!me || choiceOf(access.overwrites, everyone, "messages.read") !== "deny")
    return access.overwrites;
  const self = { kind: "person", id: me } as const;
  return choiceOf(access.overwrites, self, "messages.read") === "inherit"
    ? withChoice(access.overwrites, self, "messages.read", "allow")
    : access.overwrites;
}

export function ChannelShareAccess(props: {
  everyone: SpaceRoleDef;
  roles: SpaceRoleDef[];
  members: SpaceMember[] | undefined;
  me?: string;
  access: ShareAccess;
  disabled?: boolean;
  onChange(access: ShareAccess): void;
}) {
  const { access, onChange } = props;
  const set = (who: Who, value: PermissionChoiceValue) =>
    onChange({ ...access, overwrites: withChoice(access.overwrites, who, "messages.read", value) });
  const row = (who: Who, label: string, leading?: ReactNode) => (
    <SettingsRow key={`${who.kind}:${who.id}`} label={label} leading={leading}>
      <PermissionChoice
        label={`See the channel, for ${label}`}
        value={choiceOf(access.overwrites, who, "messages.read")}
        disabled={props.disabled}
        onChange={(value) => set(who, value)}
      />
    </SettingsRow>
  );
  const chosen = access.people
    .map((id) => props.members?.find((member) => member.user_id === id))
    .filter((member): member is SpaceMember => Boolean(member));
  const options = props.members
    ?.filter(
      (member) =>
        member.role !== "owner" &&
        member.user_id !== props.me &&
        !access.people.includes(member.user_id),
    )
    .map((member) => ({
      value: member.user_id,
      label: member.name,
      keywords: member.email ? [member.email] : undefined,
    }));
  return (
    <div className="grid gap-2">
      <SettingsSection title="Access">
        {row({ kind: "role", id: props.everyone.id }, "Everyone")}
        {props.roles.map((role) =>
          row(
            { kind: "role", id: role.id },
            role.name,
            role.color ? <RoleDot color={role.color} /> : undefined,
          ),
        )}
        {chosen.map((member) => row({ kind: "person", id: member.user_id }, member.name))}
      </SettingsSection>
      {options?.length ? (
        <SearchablePicker
          label="Add a person"
          icon={UserPlus}
          variant="quiet"
          placeholder="Add a person"
          options={options}
          value={null}
          searchLabel="Search people"
          emptyLabel="No one matches"
          onPick={(userId) => onChange({ ...access, people: [...access.people, userId] })}
        />
      ) : null}
    </div>
  );
}
