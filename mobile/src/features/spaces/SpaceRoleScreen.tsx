import { rolePatch, withPermission, type RoleDraft } from "@misty/live/spaces/roleDraft";
import { permissionGroups } from "@misty/live/spaces/rolePermissions";
import type { SpaceRoleDef } from "@misty/live/spaces/roleTypes";
import { roleRights, withRole } from "@misty/live/spaces/spaceRights";
import {
  Button,
  ButtonPair,
  ChoiceGroup,
  ColorSheet,
  ConfirmSheet,
  EmptyState,
  Field,
  FormBody,
  IconButton,
  OptionRow,
  roleSwatches,
  RowGroup,
  SearchField,
  SectionHeading,
  SwatchRow,
  SwitchRow,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Trash2 } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { me } from "@/state/chatStore";
import { spaceApi, useSpaces, type SpaceRecord } from "@/state/spaceStore";
import type { Pages } from "@/app/shell/pages";
import { MemberFace } from "./MemberFace";
import { SpacePage } from "./SpacePage";

/** One role: what it may do, who has it, and how it looks. */
export function SpaceRoleScreen({ route, navigation }: NativeStackScreenProps<Pages, "SpaceRole">) {
  const { spaceId, roleId } = route.params;
  const { change } = useSpaces.getState();
  const { doing, problem, run } = useDoing();
  const [deleting, setDeleting] = useState(false);
  const find = ({ roles }: SpaceRecord) => roles.find((item) => item.id === roleId);
  const canEdit = ({ space, members, roles }: SpaceRecord, role: SpaceRoleDef) =>
    roleRights(space, roles, members.find((item) => item.user_id === me)?.role_ids).editable(role);
  return (
    <SpacePage
      spaceId={spaceId}
      title="Role"
      named={(record) => find(record)?.name}
      onBack={navigation.goBack}
      problem={problem}
      actions={(record) => {
        const role = find(record);
        return role && !role.is_default && canEdit(record, role) ? (
          <IconButton
            label="Delete role"
            icon={Trash2}
            disabled={Boolean(doing)}
            onPress={() => setDeleting(true)}
          />
        ) : null;
      }}
    >
      {(record) => {
        const role = find(record);
        if (!role) return <EmptyState title="This role was deleted" />;
        return (
          <>
            <RoleForm
              record={record}
              role={role}
              editable={canEdit(record, role)}
              doing={doing}
              onSave={(patch) =>
                run("save", () => change(() => spaceApi.updateRole(spaceId, roleId, patch)))
              }
              onGive={(userId, has) => {
                const now = record.members.find((item) => item.user_id === userId)?.role_ids;
                void run(userId, () =>
                  change(() =>
                    spaceApi.setMemberRoles(spaceId, userId, withRole(now, roleId, has)),
                  ),
                );
              }}
            />
            <ConfirmSheet
              open={deleting}
              onClose={() => setDeleting(false)}
              title={`Delete ${role.name}?`}
              body="Everyone who has it loses it."
              confirm="Delete"
              danger
              onConfirm={async () => {
                await change(() => spaceApi.deleteRole(spaceId, roleId));
                navigation.goBack();
              }}
            />
          </>
        );
      }}
    </SpacePage>
  );
}

type Tab = "permissions" | "members" | "look";

function RoleForm({
  record,
  role,
  editable,
  doing,
  onSave,
  onGive,
}: {
  record: SpaceRecord;
  role: SpaceRoleDef;
  editable: boolean;
  doing?: string;
  /** Answers whether it was saved. */
  onSave: (patch: RoleDraft) => Promise<boolean>;
  onGive: (userId: string, has: boolean) => void;
}) {
  const [tab, setTab] = useState<Tab>("permissions");
  const [draft, setDraft] = useState<RoleDraft>({});
  const [query, setQuery] = useState("");
  const [wanted, setWanted] = useState("");
  const [mixing, setMixing] = useState(false);
  const edit = (next: RoleDraft) => setDraft((now) => ({ ...now, ...next }));
  const shown = { ...role, ...draft };
  const patch = rolePatch(role, draft);
  const dirty = Object.keys(patch).length > 0;
  const busy = Boolean(doing);
  const admin = shown.permissions.includes("administrator");
  const asked = query.trim().toLowerCase();
  const needle = wanted.trim().toLowerCase();
  const groups = permissionGroups
    .map((group) => ({
      ...group,
      permissions: group.permissions.filter(({ label }) => label.toLowerCase().includes(needle)),
    }))
    .filter((group) => group.permissions.length);
  return (
    <FormBody
      contentStyle={{ paddingTop: 12, paddingBottom: 18, gap: 12 }}
      footClassName="px-3"
      foot={
        dirty ? (
          <ButtonPair>
            <Button
              size="lg"
              variant="quiet"
              label="Discard"
              disabled={busy}
              onPress={() => setDraft({})}
            />
            <Button
              size="lg"
              variant="primary"
              label="Save"
              busy={doing === "save"}
              disabled={busy || !shown.name.trim()}
              onPress={() => void onSave(patch).then((saved) => saved && setDraft({}))}
            />
          </ButtonPair>
        ) : undefined
      }
    >
      {role.is_default ? null : (
        <View className="px-4">
          <ChoiceGroup
            label="Show"
            value={tab}
            onChange={setTab}
            options={[
              { value: "permissions", label: "Permissions" },
              { value: "members", label: "Members" },
              { value: "look", label: "Look" },
            ]}
          />
        </View>
      )}
      {tab === "permissions" ? (
        <SearchField
          label="Search permissions"
          value={wanted}
          onChangeText={setWanted}
          className="mx-3"
        />
      ) : null}
      {tab === "permissions" && !groups.length ? (
        <Text tone="muted" className="px-6 pt-4 text-center">
          No permission matches “{wanted.trim()}”
        </Text>
      ) : null}
      {tab === "permissions"
        ? groups.map((group) => (
            <View key={group.title}>
              <SectionHeading title={group.title} />
              <RowGroup>
                {group.permissions.map(({ permission, label, line }) => {
                  // An administrator has all the others too.
                  const held = admin && permission !== "administrator";
                  return (
                    <SwitchRow
                      key={permission}
                      label={label}
                      line={line}
                      on={held || shown.permissions.includes(permission)}
                      disabled={
                        !editable || held || (role.is_default && permission === "administrator")
                      }
                      onChange={(on) =>
                        edit({ permissions: withPermission(shown.permissions, permission, on) })
                      }
                    />
                  );
                })}
              </RowGroup>
            </View>
          ))
        : null}
      {tab === "members" ? (
        <View>
          {record.members.length > 8 ? (
            <SearchField
              label="Search people"
              value={query}
              onChangeText={setQuery}
              className="mx-3 mb-2"
            />
          ) : null}
          {record.members
            .filter((member) => member.name.toLowerCase().includes(asked))
            .map((member) => {
              const has = Boolean(member.role_ids?.includes(role.id));
              return (
                <OptionRow
                  key={member.user_id}
                  many
                  mark={<MemberFace id={member.user_id} name={member.name} />}
                  label={member.name}
                  selected={has}
                  disabled={!editable || busy}
                  onPress={() => onGive(member.user_id, !has)}
                />
              );
            })}
        </View>
      ) : null}
      {tab === "look" ? (
        <>
          <View className="px-3">
            <Field
              label="Name"
              value={shown.name}
              onChangeText={(name) => edit({ name })}
              maxLength={64}
              editable={editable}
              returnKeyType="done"
            />
          </View>
          <SwatchRow
            label="Color"
            value={shown.color}
            swatches={roleSwatches}
            onChange={(color) => editable && edit({ color: color ?? "" })}
            onOther={editable ? () => setMixing(true) : undefined}
          />
          <ColorSheet
            open={mixing}
            onClose={() => setMixing(false)}
            title="Role color"
            value={shown.color}
            onPick={(color) => edit({ color })}
          />
          <RowGroup>
            <SwitchRow
              label="Listed apart in the member list"
              on={shown.hoist}
              disabled={!editable}
              onChange={(hoist) => edit({ hoist })}
            />
            <SwitchRow
              label="Anyone can @mention it"
              on={shown.mentionable}
              disabled={!editable}
              onChange={(mentionable) => edit({ mentionable })}
            />
          </RowGroup>
        </>
      ) : null}
    </FormBody>
  );
}
