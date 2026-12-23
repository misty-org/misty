import type { SpaceSecurity } from "@misty/work/spaces/security_api";
import { canManageSpaceLifecycle } from "@misty/work/spaces/space_lifecycle";
import { canDeleteSpace, canEditSpace, canManageSecurity } from "@misty/work/spaces/space_settings_pages";
import { roleRights, spaceCan } from "@misty/work/spaces/space_rights";
import { ConfirmSheet, Field, GroupRow, Notice, RowGroup, SectionHeading, SwitchRow } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { BellOff, LogOut, PencilLine, ShieldCheck, Trash2, UserPlus, Users } from "lucide-react-native";
import { useCallback, useEffect, useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { reasonOf, useDoing } from "@/model/asked";
import { useNotices } from "@/model/notice_store";
import { spaceApi, useSpaces } from "@/model/space_store";
import { NameSheet } from "@/shell/NameSheet";
import type { Pages } from "@/shell/pages";
import { InviteSheet } from "./InviteSheet";
import { SpacePage } from "./SpacePage";

/** A Space's settings: its name, its people and roles, who can open it, and leaving it. */
export function SpaceScreen({ route, navigation }: NativeStackScreenProps<Pages, "Space">) {
  const { id } = route.params;
  const { change } = useSpaces.getState();
  const { bottom } = useSafeAreaInsets();
  const [sheet, setSheet] = useState<"name" | "invite" | "leave" | "delete">();
  const [typed, setTyped] = useState("");
  const muted = useNotices((state) => state.mutedSpaces.includes(id));
  const close = () => setSheet(undefined);
  const gone = () => navigation.popToTop();
  return (
    <SpacePage spaceId={id} title="Space settings" onBack={navigation.goBack}>
      {({ space, members, roles }) => (
        <ScrollView className="flex-1" contentContainerClassName="gap-3 pt-3" contentContainerStyle={{ paddingBottom: bottom + 18 }}>
          <RowGroup>
            <GroupRow icon={PencilLine} label="Name" value={space.name} acts onPress={canEditSpace(space) ? () => setSheet("name") : undefined} />
            {space.is_personal ? null : <GroupRow icon={Users} label="People" value={String(members.length)} onPress={() => navigation.navigate("SpacePeople", { id })} />}
            {spaceCan(space, "roles.manage") || spaceCan(space, "channels.manage") ? (
              <GroupRow icon={ShieldCheck} label="Roles and channels" value={String(roleRights(space, roles, []).custom.length)} onPress={() => navigation.navigate("SpaceRoles", { id })} />
            ) : null}
            {spaceCan(space, "space.invite") ? <GroupRow icon={UserPlus} label="Invite people" acts onPress={() => setSheet("invite")} /> : null}
          </RowGroup>
          <RowGroup>
            <SwitchRow icon={BellOff} label="Mute this Space" line="On this phone, for every chat in it" on={muted} onChange={(on) => useNotices.getState().muteSpace(id, on)} />
          </RowGroup>
          {canManageSecurity(space) ? <Security spaceId={id} /> : null}
          {canManageSpaceLifecycle(space, "leave") || canDeleteSpace(space) ? (
            <RowGroup>
              {canManageSpaceLifecycle(space, "leave") ? <GroupRow icon={LogOut} label="Leave Space" danger acts onPress={() => setSheet("leave")} /> : null}
              {canDeleteSpace(space) ? (
                <GroupRow
                  icon={Trash2}
                  label="Delete Space"
                  danger
                  acts
                  onPress={() => {
                    setTyped("");
                    setSheet("delete");
                  }}
                />
              ) : null}
            </RowGroup>
          ) : null}
          <NameSheet open={sheet === "name"} onClose={close} title="Rename Space" start={space.name} confirm="Rename" limit={64} onConfirm={(name) => change(() => spaceApi.rename(id, name))} />
          <InviteSheet spaceId={id} open={sheet === "invite"} onClose={close} />
          <ConfirmSheet
            open={sheet === "leave"}
            onClose={close}
            title={`Leave ${space.name}?`}
            body="You lose access now, and need a new invitation to come back. What you shared stays."
            confirm="Leave"
            danger
            onConfirm={async () => {
              await change(() => spaceApi.leave(id));
              gone();
            }}
          />
          <ConfirmSheet
            open={sheet === "delete"}
            onClose={close}
            title={`Delete ${space.name}?`}
            body={`Everything in it is deleted for everyone. This can’t be undone. Type ${space.name} to delete it.`}
            confirm="Delete"
            danger
            disabled={typed !== space.name}
            onConfirm={async () => {
              await change(() => spaceApi.delete(id, typed));
              gone();
            }}
          >
            <Field label="Space name" value={typed} onChangeText={setTyped} autoCapitalize="none" autoCorrect={false} />
          </ConfirmSheet>
        </ScrollView>
      )}
    </SpacePage>
  );
}

const rows: { key: keyof SpaceSecurity; label: string; line: string }[] = [
  { key: "require_second_factor", label: "Require two-factor authentication", line: "Members without it can’t open this Space until they turn it on" },
  { key: "approve_joins", label: "Approve joins", line: "Someone who accepts an invitation waits until an admin lets them in" },
];

/** Who can open the Space. Each switch is saved as it is changed. */
function Security({ spaceId }: { spaceId: string }) {
  const [settings, setSettings] = useState<SpaceSecurity>();
  const [unread, setUnread] = useState<string>();
  const { doing, problem, run } = useDoing();
  const load = useCallback(async () => {
    setUnread(undefined);
    try {
      setSettings(await spaceApi.security.get(spaceId));
    } catch (reason) {
      setUnread(reasonOf(reason));
    }
  }, [spaceId]);
  useEffect(() => void load(), [load]);
  const wrong = problem ?? unread;
  return (
    <View>
      <SectionHeading title="Security" />
      {wrong ? <Notice tone="error" message={wrong} action={problem ? undefined : { label: "Try again", onPress: () => void load() }} className="mx-3 mb-2" /> : null}
      {settings ? (
        <RowGroup>
          {rows.map(({ key, ...row }) => (
            <SwitchRow key={key} {...row} on={settings[key]} disabled={Boolean(doing)} onChange={(on) => void run(key, async () => setSettings(await spaceApi.security.set(spaceId, { ...settings, [key]: on })))} />
          ))}
        </RowGroup>
      ) : null}
    </View>
  );
}
