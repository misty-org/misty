import { avatarOutline } from "@misty/live/spaces/avatarDecoration";
import type { SpaceSecurity } from "@misty/live/spaces/securityApi";
import { canManageSpaceLifecycle } from "@misty/live/spaces/spaceLifecycle";
import {
  canDeleteSpace,
  canEditSpace,
  canManageSecurity,
} from "@misty/live/spaces/spaceSettingsPages";
import { roleRights, spaceCan } from "@misty/live/spaces/spaceRights";
import {
  Button,
  ConfirmSheet,
  Field,
  GroupRow,
  Notice,
  Press,
  RowGroup,
  SectionHeading,
  SwitchRow,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  BellOff,
  Cpu,
  LogOut,
  PencilLine,
  ShieldCheck,
  Trash2,
  UserPlus,
  Users,
} from "lucide-react-native";
import { useCallback, useEffect, useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { PictureSheet } from "@/features/account/PictureSheet";
import { useAccount } from "@/state/accountStore";
import { useDoing } from "@/state/asked";
import { reasonOf } from "@/state/reason";
import { useNotices } from "@/state/noticeStore";
import { useShared } from "@/state/sharedStore";
import { spaceApi, useSpaces } from "@/state/spaceStore";
import { useWorkspaceList } from "@/state/workspaceStore";
import { NameSheet } from "@/app/shell/NameSheet";
import type { Pages } from "@/app/shell/pages";
import { phoneWord } from "@/app/shell/thisPhone";
import { InviteSheet } from "./InviteSheet";
import { needsSecondFactor } from "./secondFactor";
import { setSpaceOutline, setSpacePicture } from "./spacePicture";
import { SpaceFace } from "./SpaceFace";
import { SpacePage } from "./SpacePage";
import { TeamEnvironmentSheet } from "./TeamEnvironmentSheet";

/** A Space's settings: its name, its people and roles, who can open it, and leaving it. */
export function SpaceScreen({ route, navigation }: NativeStackScreenProps<Pages, "Space">) {
  const { id } = route.params;
  const { change } = useSpaces.getState();
  const { bottom } = useSafeAreaInsets();
  const [sheet, setSheet] = useState<
    "name" | "picture" | "invite" | "team-env" | "leave" | "delete"
  >();
  const [typed, setTyped] = useState("");
  const muted = useNotices((state) => state.mutedSpaces.includes(id));
  const close = () => setSheet(undefined);
  // Without another Space, this page is gone already and the first one is asked for.
  const gone = () => (useSpaces.getState().none ? undefined : navigation.popToTop());
  return (
    <SpacePage spaceId={id} title="Space settings" onBack={navigation.goBack}>
      {({ space, members, roles }) => (
        <ScrollView
          className="flex-1"
          contentContainerClassName="w-full max-w-3xl self-center gap-3 pt-3"
          contentContainerStyle={{ paddingBottom: bottom + 18 }}
        >
          <View className="items-center gap-2 pb-1">
            {canEditSpace(space) ? (
              <>
                <Press
                  accessibilityLabel="Edit Space picture"
                  wash="rounded-[22px] bg-control-active"
                  onPress={() => setSheet("picture")}
                >
                  <SpaceFace space={space} size="xl" />
                </Press>
                <Button
                  size="sm"
                  variant="quiet"
                  label="Edit picture"
                  onPress={() => setSheet("picture")}
                />
              </>
            ) : (
              <SpaceFace space={space} size="xl" />
            )}
          </View>
          <RowGroup>
            <GroupRow
              icon={PencilLine}
              label="Name"
              value={space.name}
              acts
              onPress={canEditSpace(space) ? () => setSheet("name") : undefined}
            />
            <GroupRow
              icon={Users}
              label="People"
              value={String(members.length)}
              onPress={() => navigation.navigate("SpacePeople", { id })}
            />
            {spaceCan(space, "roles.manage") || spaceCan(space, "channels.manage") ? (
              <GroupRow
                icon={ShieldCheck}
                label="Roles and channels"
                value={String(roleRights(space, roles, []).custom.length)}
                onPress={() => navigation.navigate("SpaceRoles", { id })}
              />
            ) : null}
            {spaceCan(space, "space.invite") ? (
              <GroupRow
                icon={UserPlus}
                label="Invite people"
                acts
                onPress={() => setSheet("invite")}
              />
            ) : null}
            <GroupRow icon={Cpu} label="Team agents" acts onPress={() => setSheet("team-env")} />
          </RowGroup>
          <RowGroup>
            <SwitchRow
              icon={BellOff}
              label="Mute this Space"
              line={`On this ${phoneWord}, for every chat in it`}
              on={muted}
              onChange={(on) => useNotices.getState().muteSpace(id, on)}
            />
          </RowGroup>
          {canManageSecurity(space) ? (
            <Security spaceId={id} onTurnOn={() => navigation.navigate("TwoFactor")} />
          ) : null}
          {canManageSpaceLifecycle(space, "leave") || canDeleteSpace(space) ? (
            <RowGroup>
              {canManageSpaceLifecycle(space, "leave") ? (
                <GroupRow
                  icon={LogOut}
                  label="Leave Space"
                  danger
                  acts
                  onPress={() => setSheet("leave")}
                />
              ) : null}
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
          <NameSheet
            open={sheet === "name"}
            onClose={close}
            title="Rename Space"
            start={space.name}
            confirm="Rename"
            limit={64}
            onConfirm={(name) => change(() => spaceApi.rename(id, name))}
          />
          <PictureSheet
            open={sheet === "picture"}
            onClose={close}
            title="Edit Space picture"
            face={<SpaceFace space={space} size="xl" />}
            outline={avatarOutline(space.avatar_decoration)}
            onPicture={(uri) => change(() => setSpacePicture(id, uri))}
            onOutline={(color) => change(() => setSpaceOutline(id, color))}
            onRemove={space.avatar_version ? () => change(() => setSpacePicture(id)) : undefined}
          />
          <InviteSheet spaceId={id} open={sheet === "invite"} onClose={close} />
          <TeamEnvironmentSheet spaceId={id} open={sheet === "team-env"} onClose={close} />
          <ConfirmSheet
            open={sheet === "leave"}
            onClose={close}
            title={`Leave ${space.name}?`}
            body="You lose access now, and need a new invitation to come back. What you shared stays, and your workspaces from it can be restored into another Space."
            confirm="Leave"
            danger
            onConfirm={async () => {
              await change(() => spaceApi.leave(id));
              useShared.getState().forgetSpace(id);
              void useWorkspaceList.getState().load();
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
              useShared.getState().forgetSpace(id);
              void useWorkspaceList.getState().load();
              gone();
            }}
          >
            <Field
              label="Space name"
              value={typed}
              onChangeText={setTyped}
              autoCapitalize="none"
              autoCorrect={false}
            />
          </ConfirmSheet>
        </ScrollView>
      )}
    </SpacePage>
  );
}

const rows: { key: keyof SpaceSecurity; label: string; line: string }[] = [
  {
    key: "require_second_factor",
    label: "Require two-factor authentication",
    line: "Members without it can’t open this Space until they turn it on",
  },
  {
    key: "approve_joins",
    label: "Approve joins",
    line: "Someone who accepts an invitation waits until an admin lets them in",
  },
];

/** Who can open the Space. Each switch is saved as it is changed. */
function Security({
  spaceId,
  onTurnOn,
}: {
  spaceId: string;
  /** Opens two-factor for their own account. */ onTurnOn: () => void;
}) {
  const twoFactor = useAccount((state) => state.account?.twoFactor);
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
  // Asking everyone for what they don't have on would close the Space to themselves.
  const first = Boolean(settings) && !twoFactor && !settings?.require_second_factor;
  return (
    <View>
      <SectionHeading title="Security" />
      {wrong ? (
        <Notice
          tone="error"
          message={wrong}
          action={problem ? undefined : { label: "Try again", onPress: () => void load() }}
          className="mx-3 mb-2"
        />
      ) : null}
      {settings ? (
        <RowGroup>
          {rows.map(({ key, ...row }) => (
            <SwitchRow
              key={key}
              {...row}
              line={
                first && key === "require_second_factor"
                  ? "Turn it on for your own account first"
                  : row.line
              }
              on={settings[key]}
              disabled={Boolean(doing) || (first && key === "require_second_factor")}
              onChange={(on) =>
                void run(key, async () => {
                  try {
                    setSettings(await spaceApi.security.set(spaceId, { ...settings, [key]: on }));
                  } catch (reason) {
                    throw needsSecondFactor(reason)
                      ? new Error("Turn on two-factor authentication for your account first.")
                      : reason;
                  }
                })
              }
            />
          ))}
        </RowGroup>
      ) : null}
      {first ? (
        <Button label="Turn on two-factor" className="mx-3 mt-2 self-start" onPress={onTurnOn} />
      ) : null}
    </View>
  );
}
