import type { SharedWorkspaceInvite } from "@misty/live/spaces/sharedWorkspaceAccess";
import type { SpaceInvitation } from "@misty/live/spaces/spaceTypes";
import { isJoinPending } from "@misty/live/spaces/spacesApi";
import { Button, Notice, Text } from "@misty-ui/mobile";
import { useIsFocused, useNavigation } from "@react-navigation/native";
import { useEffect, useState } from "react";
import { View } from "react-native";
import { useAccount } from "@/state/accountStore";
import { useDoing } from "@/state/asked";
import { useChats } from "@/state/chatStore";
import { useShared } from "@/state/sharedStore";
import { spaceApi, useSpaces } from "@/state/spaceStore";
import type { PagesNavigation } from "@/app/shell/pages";
import { asksForSecondFactor, joinWaits, needsSecondFactor } from "./secondFactor";

/** What others asked the person to join, and the Spaces that open once two-factor is on. */
export function Invitations({
  onJoined,
  onLeave,
}: {
  onJoined?: () => void;
  /** Called before another page opens. */ onLeave?: () => void;
}) {
  const navigation = useNavigation<PagesNavigation>();
  const { closed, invitations, load, change } = useSpaces();
  const incomingWorkspaceInvites = useShared((state) => state.incomingInvites);
  const workspaceInvites = incomingWorkspaceInvites.filter((item) => item.status === "pending");
  const twoFactor = useAccount((state) => state.account?.twoFactor);
  const { doing, problem, run } = useDoing();
  const [waiting, setWaiting] = useState<string>();
  const [locked, setLocked] = useState<string>();
  const shut = closed.length > 0;
  const focused = useIsFocused();
  useEffect(() => {
    // Not over the page that turned it on: that one still shows the backup codes.
    if (focused && twoFactor && shut) void load();
  }, [focused, load, shut, twoFactor]);
  useEffect(() => {
    if (focused) void useShared.getState().loadIncomingInvites();
  }, [focused]);

  const answer = (invitation: SpaceInvitation, accept: boolean) =>
    void run(invitation.id, async () => {
      setLocked(undefined);
      const said: unknown = await change(() => spaceApi.respondInvite(invitation.id, accept)).catch(
        (reason: unknown) => {
          if (!needsSecondFactor(reason)) throw reason;
          setLocked(invitation.space_name);
        },
      );
      if (!accept || !said) return;
      if (isJoinPending(said)) return setWaiting(invitation.space_name);
      useChats.getState().openSpace((said as { id?: string }).id ?? invitation.space_id);
      onJoined?.();
    });
  const answerWorkspaceInvite = (invite: SharedWorkspaceInvite, accept: boolean) =>
    void run(invite.id, async () => {
      await useShared.getState().respondWorkspaceInvite(invite, accept ? "accept" : "decline");
      if (!accept) return;
      useChats.getState().openSpace(invite.space_id);
      onLeave?.();
      navigation.navigate("SharedWorkspace", { spaceId: invite.space_id, id: invite.workspace_id });
    });
  const asking = twoFactor
    ? []
    : [...(locked ? [locked] : []), ...closed.map((space) => space.name)];
  if (!problem && !waiting && !asking.length && !invitations.length && !workspaceInvites.length)
    return null;
  return (
    <View className="gap-2">
      {problem ? <Notice tone="error" message={problem} /> : null}
      {waiting ? <Notice message={joinWaits(waiting)} /> : null}
      {asking.map((name, index) => (
        <Notice
          key={index}
          message={asksForSecondFactor(name)}
          action={{
            label: "Turn on",
            onPress: () => {
              onLeave?.();
              navigation.navigate("TwoFactor");
            },
          }}
        />
      ))}
      {invitations.map((invitation) => (
        <View key={invitation.id} className="gap-2.5 rounded-xl bg-row-hover px-3.5 py-3">
          <Text>{`${invitation.inviter_name || "Someone"} invited you to ${invitation.space_name}`}</Text>
          <View className="flex-row gap-2">
            <Button
              label="Decline"
              variant="quiet"
              disabled={Boolean(doing)}
              onPress={() => answer(invitation, false)}
            />
            <Button
              label="Join"
              variant="primary"
              busy={doing === invitation.id}
              disabled={Boolean(doing)}
              onPress={() => answer(invitation, true)}
            />
          </View>
        </View>
      ))}
      {workspaceInvites.map((invite) => (
        <View key={invite.id} className="gap-2.5 rounded-xl bg-row-hover px-3.5 py-3">
          <Text>
            {`${invite.inviter_name || "Someone"} invited you to shared workspace “${invite.workspace_name || "Untitled"}”${invite.space_name ? ` in ${invite.space_name}` : ""}`}
          </Text>
          <View className="flex-row gap-2">
            <Button
              label="Decline"
              variant="quiet"
              disabled={Boolean(doing)}
              onPress={() => answerWorkspaceInvite(invite, false)}
            />
            <Button
              label="Accept"
              variant="primary"
              busy={doing === invite.id}
              disabled={Boolean(doing)}
              onPress={() => answerWorkspaceInvite(invite, true)}
            />
          </View>
        </View>
      ))}
    </View>
  );
}
