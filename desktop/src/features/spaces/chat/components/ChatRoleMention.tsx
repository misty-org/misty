import { useMemo } from "react";
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
  Pressable,
  RoleDot,
  RoleMention,
  Text,
} from "@misty-ui/desktop";
import { usePersonOpener } from "@/features/spaces/members/personOpener";
import { useSpaceRolesStore } from "@/features/spaces/roles/useSpaceRoles";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { ChatAvatar } from "./ChatAvatar";

export function ChatRoleMention(props: { roleId: string; label: string }) {
  const openPerson = usePersonOpener();
  const rolesBySpace = useSpaceRolesStore((state) => state.bySpace);
  const match = useMemo(() => {
    for (const [spaceId, roles] of Object.entries(rolesBySpace)) {
      const found = roles.find((item) => item.id === props.roleId);
      if (found) return { spaceId, role: found };
    }
    return undefined;
  }, [rolesBySpace, props.roleId]);
  const members = useSpacesStore((state) =>
    match ? state.membersBySpace[match.spaceId] : undefined,
  );
  const role = match?.role;
  const roleMembers = (members ?? []).filter((member) =>
    role?.is_default ? true : Boolean(member.role_ids?.includes(props.roleId)),
  );
  const displayLabel = role?.icon ? `${role.icon} ${role.name}` : (role?.name ?? props.label);

  if (!match) {
    return <RoleMention color={role?.color || undefined} label={displayLabel} />;
  }

  return (
    <Popover>
      <PopoverTrigger asChild>
        <RoleMention color={role?.color || undefined} label={displayLabel} onClick={() => {}} />
      </PopoverTrigger>
      <PopoverContent align="start">
        <div className="w-60 p-1">
          <div className="flex items-center gap-1.5 px-1.5 pb-1.5">
            <RoleDot color={role?.color || ""} />
            {role?.icon ? <span aria-hidden="true">{role.icon}</span> : null}
            <Text size="control" weight="semibold" tone="bright" className="min-w-0 flex-1">
              {role?.name ?? props.label}
            </Text>
            <Text size="caption" tone="muted">
              {String(roleMembers.length)}
            </Text>
          </div>
          {roleMembers.length === 0 ? (
            <Text as="p" size="meta" tone="muted" className="px-1.5 py-1">
              No members have this role
            </Text>
          ) : (
            <div className="misty-scrollbar flex max-h-56 flex-col gap-0.5 overflow-y-auto">
              {roleMembers.map((member) => (
                <Pressable
                  key={member.user_id}
                  type="button"
                  className="flex items-center gap-2 rounded-sm px-1.5 py-1 text-left hover:bg-row-hover"
                  onClick={() => openPerson?.({ user_id: member.user_id, name: member.name })}
                >
                  <ChatAvatar id={member.user_id} name={member.name} size="xs" />
                  <Text size="meta" tone="default" className="min-w-0 flex-1">
                    {member.name}
                  </Text>
                </Pressable>
              ))}
            </div>
          )}
        </div>
      </PopoverContent>
    </Popover>
  );
}
