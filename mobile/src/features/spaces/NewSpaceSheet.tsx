import { inviteToken } from "@misty/live/spaces/inviteToken";
import type { SpaceInvitationPreview } from "@misty/live/spaces/spaceTypes";
import { isJoinPending } from "@misty/live/spaces/spacesApi";
import {
  BottomSheet,
  Button,
  ButtonPair,
  ChoiceGroup,
  Field,
  Notice,
  Text,
} from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { useRef, useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useChats } from "@/state/chatStore";
import { spaceApi, useSpaces } from "@/state/spaceStore";
import { goHome } from "@/app/shell/goHome";
import type { PagesNavigation } from "@/app/shell/pages";
import { asksForSecondFactor, joinWaits, needsSecondFactor } from "./secondFactor";

type Way = "create" | "join";

/** Makes a Space, or joins one with the link of an invitation. */
export function NewSpaceSheet({
  open,
  invite = "",
  onClose,
}: {
  open: boolean;
  /** The link of an invitation someone opened, already filled in. */ invite?: string;
  onClose: () => void;
}) {
  const [way, setWay] = useState<Way>("create");
  const [name, setName] = useState("");
  const [link, setLink] = useState("");
  const [found, setFound] = useState<{ token: string; preview: SpaceInvitationPreview }>();
  const [waiting, setWaiting] = useState<string>();
  const [locked, setLocked] = useState(false);
  const navigation = useNavigation<PagesNavigation>();
  const { doing, problem, setProblem, run } = useDoing();
  /** Stays the same while the same Space is tried again, so a lost answer never makes two. */
  const key = useRef("");
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setName("");
      setLink(invite);
      if (invite) setWay("join");
      setFound(undefined);
      setWaiting(undefined);
      setLocked(false);
      setProblem(undefined);
    }
  }
  const { change } = useSpaces.getState();
  const enter = (id: string) => {
    useChats.getState().openSpace(id);
    onClose();
    goHome(navigation);
  };
  const create = () =>
    void run("create", async () => {
      key.current ||= `${Date.now()}-${Math.random().toString(36).slice(2)}`;
      const { space } = await change(() =>
        spaceApi.createSpace({ name: name.trim() }, key.current),
      );
      key.current = "";
      enter(space.id);
    });
  const look = () =>
    void run("look", async () => {
      const token = inviteToken(link);
      if (!token) throw new Error("That isn’t an invite link.");
      setFound({ token, preview: await spaceApi.invitationPreview(token) });
    });
  const join = () =>
    found &&
    void run("join", async () => {
      const joined: unknown = await change(() => spaceApi.redeemInvitation(found.token)).catch(
        (reason: unknown) => {
          if (!needsSecondFactor(reason)) throw reason;
          setLocked(true);
        },
      );
      if (!joined) return;
      if (isJoinPending(joined)) setWaiting(found.preview.space_name);
      else enter((joined as { id: string }).id);
    });
  const step =
    way === "create"
      ? { label: "Create Space", ready: Boolean(name.trim()), act: create }
      : found
        ? { label: "Join", ready: true, act: join }
        : { label: "Next", ready: Boolean(link.trim()), act: look };
  const submit = () => (step.ready && !doing ? step.act() : undefined);
  return (
    <BottomSheet
      open={open}
      onClose={onClose}
      title="New Space"
      footer={
        waiting ? (
          <Button
            size="lg"
            variant="secondary"
            label="Done"
            onPress={onClose}
            className="mx-3 mt-4"
          />
        ) : (
          <ButtonPair className="px-3 pt-4">
            <Button
              size="lg"
              variant="quiet"
              label="Cancel"
              disabled={Boolean(doing)}
              onPress={onClose}
            />
            <Button
              size="lg"
              variant="primary"
              label={step.label}
              busy={Boolean(doing)}
              disabled={!step.ready}
              onPress={step.act}
            />
          </ButtonPair>
        )
      }
    >
      {waiting ? (
        <Notice message={joinWaits(waiting)} className="mx-3" />
      ) : (
        <View className="gap-4 px-3">
          <ChoiceGroup
            label="How"
            value={way}
            options={[
              { value: "create", label: "Create" },
              { value: "join", label: "Join with an invite" },
            ]}
            onChange={(next) => {
              setWay(next);
              setProblem(undefined);
            }}
          />
          {way === "create" ? (
            <Field
              label="Name"
              value={name}
              onChangeText={(text) => {
                setName(text);
                key.current = "";
              }}
              placeholder="Design team"
              maxLength={64}
              error={problem}
              returnKeyType="done"
              onSubmitEditing={submit}
            />
          ) : (
            <>
              <Field
                label="Invite link"
                value={link}
                onChangeText={(text) => {
                  setLink(text);
                  setFound(undefined);
                  setLocked(false);
                  setProblem(undefined);
                }}
                placeholder="misty://open/invite/…"
                autoCapitalize="none"
                autoCorrect={false}
                error={problem}
                returnKeyType="go"
                onSubmitEditing={submit}
              />
              {locked && found ? (
                <Notice
                  message={asksForSecondFactor(found.preview.space_name)}
                  action={{
                    label: "Turn on",
                    onPress: () => {
                      onClose();
                      navigation.navigate("TwoFactor");
                    },
                  }}
                />
              ) : null}
              {found && !locked ? (
                <Text tone="muted">{`${found.preview.inviter_name || "Someone"} invited you to ${found.preview.space_name}.`}</Text>
              ) : null}
            </>
          )}
        </View>
      )}
    </BottomSheet>
  );
}
