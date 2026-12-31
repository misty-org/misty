import { Checkbox, ListRow, RoleDot, RowGroupSection } from "@misty-ui/desktop";
import type { SpaceRoleDef } from "@/features/spaces/api/dto/entities";
import { toggledRole, type RoleAccess } from "@misty/work/spaces/channelRoleAccess";

export function ChannelAccessRows(props: {
  defaultRole: SpaceRoleDef;
  customRoles: SpaceRoleDef[];
  access: RoleAccess;
  onChange(access: RoleAccess): void;
}) {
  const { access, onChange } = props;
  const setEveryone = (on: boolean) =>
    onChange(on ? { everyone: true, roleIds: [] } : { ...access, everyone: false });
  const toggle = (roleId: string, checked: boolean) =>
    onChange(toggledRole(access, roleId, checked));
  return (
    <RowGroupSection title="Access" as="ul">
      <li>
        <ListRow
          label={props.defaultRole.name}
          trailing={
            <Checkbox
              aria-label={props.defaultRole.name}
              checked={access.everyone}
              onCheckedChange={(checked) => setEveryone(Boolean(checked))}
            />
          }
          onOpen={() => setEveryone(!access.everyone)}
        />
      </li>
      {props.customRoles.map((role) => {
        const checked = !access.everyone && access.roleIds.includes(role.id);
        return (
          <li key={role.id}>
            <ListRow
              label={role.name}
              leading={role.color ? <RoleDot color={role.color} /> : undefined}
              trailing={
                <Checkbox
                  aria-label={role.name}
                  checked={checked}
                  onCheckedChange={(next) => toggle(role.id, Boolean(next))}
                />
              }
              onOpen={() => toggle(role.id, !checked)}
            />
          </li>
        );
      })}
    </RowGroupSection>
  );
}
