import { inviteTyped } from "@misty/live/spaces/invitations";
import type { SpaceInvitation } from "@misty/live/spaces/spaceTypes";
import { BottomSheet, Button, ButtonPair, Field, Notice } from "@misty-ui/mobile";
import * as Clipboard from "expo-clipboard";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { spaceApi, useSpace } from "@/state/spaceStore";

/** Invites someone by email or username. Its link can be copied, in case the email doesn't come. */
export function InviteSheet({
  spaceId,
  open,
  onClose,
  onInvited,
}: {
  spaceId: string;
  open: boolean;
  onClose: () => void;
  onInvited?: () => void;
}) {
  const name = useSpace(spaceId)?.space.name ?? "this Space";
  const [who, setWho] = useState("");
  const [sent, setSent] = useState<{ who: string; invitation: SpaceInvitation }>();
  const [copied, setCopied] = useState(false);
  const { doing, problem, setProblem, run } = useDoing();
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setWho("");
      setSent(undefined);
      setProblem(undefined);
    }
  }
  const link = sent?.invitation.link;
  const invite = () =>
    who.trim() &&
    void run("invite", async () => {
      setSent(await inviteTyped(spaceApi, spaceId, who));
      setCopied(false);
      setWho("");
      onInvited?.();
    });
  return (
    <BottomSheet
      open={open}
      onClose={onClose}
      title={`Invite to ${name}`}
      footer={
        <ButtonPair className="px-3 pt-4">
          <Button
            size="lg"
            variant="quiet"
            label={sent ? "Done" : "Cancel"}
            disabled={Boolean(doing)}
            onPress={onClose}
          />
          <Button
            size="lg"
            variant="primary"
            label="Invite"
            busy={doing === "invite"}
            disabled={!who.trim()}
            onPress={invite}
          />
        </ButtonPair>
      }
    >
      <View className="gap-3 px-3">
        {sent ? (
          <Notice
            message={copied ? "Link copied" : `Invitation sent to ${sent.who}`}
            action={
              link && !copied
                ? {
                    label: "Copy link",
                    onPress: () => void Clipboard.setStringAsync(link).then(() => setCopied(true)),
                  }
                : undefined
            }
          />
        ) : null}
        <Field
          label="Email or username"
          error={problem}
          value={who}
          onChangeText={(text) => {
            setWho(text);
            setProblem(undefined);
          }}
          placeholder="name@example.com"
          autoCapitalize="none"
          autoCorrect={false}
          keyboardType="email-address"
          returnKeyType="send"
          onSubmitEditing={invite}
        />
      </View>
    </BottomSheet>
  );
}
