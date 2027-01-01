import { readMistyLink } from "@misty/core/links/mistyLink";
import { spaceInitials, spaceTone } from "@misty/live/spaces/spaceFace";
import { Button, ButtonPair, Field, Notice, SpaceTile, StepPage, Text } from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { useEffect, useState, type ReactNode } from "react";
import { inviteToken } from "@/features/account/rules";
import { useAttempt } from "@/features/account/useAttempt";
import { client, useAccount } from "@/state/accountStore";
import { SecondFactorNeeded, type Invite } from "@/state/accountTypes";
import { useOpenedLink } from "@/state/openedLink";
import { useSpaces } from "@/state/spaceStore";
import type { PagesNavigation } from "@/app/shell/pages";
import { Invitations } from "@/features/spaces/Invitations";
import { asksForSecondFactor } from "@/features/spaces/secondFactor";
import type { StepProps } from "./SetupScreen";

/** Makes the person's first Space, or lets them into someone else's: with a link, or as they were invited already. */
export function SpaceStep({
  onDone,
  onSkip,
  children,
  ...step
}: StepProps & {
  /** Goes on without one, while a request to join waits. */
  onSkip?: () => void;
  /** What goes under it, such as a way out. */
  children?: ReactNode;
}) {
  const navigation = useNavigation<PagesNavigation>();
  const [joining, setJoining] = useState(false);
  const [name, setName] = useState("");
  const [link, setLink] = useState("");
  const [invite, setInvite] = useState<Invite>();
  const [waits, setWaits] = useState(false);
  const [locked, setLocked] = useState(false);
  const twoFactor = useAccount((state) => state.account?.twoFactor);
  const url = useOpenedLink((state) => state.url);
  const { busy, problem, attempt, clear } = useAttempt();
  const token = inviteToken(link);
  const [once] = useState(() => `phone-${Date.now()}-${Math.random().toString(36).slice(2)}`);
  // The app opens on what is known of the Spaces, so they are read before it does.
  const enter = async () => {
    await useSpaces.getState().load();
    onDone();
  };
  const run = async (act: () => Promise<unknown>) => (await attempt(act)) && enter();
  const swap = (next: boolean) => {
    clear();
    setInvite(undefined);
    setLocked(false);
    setJoining(next);
  };
  const find = (its: string | undefined) =>
    its && void attempt(async () => setInvite(await client.invite(its)));
  const join = (its: string) =>
    void attempt(async () => {
      setLocked(false);
      const said = await client.join(its).catch((reason: unknown) => {
        if (!(reason instanceof SecondFactorNeeded)) throw reason;
        setLocked(true);
      });
      if (said === "waits") setWaits(true);
      else if (said) await enter();
    });

  // Someone may have been invited before they had an account.
  useEffect(() => void useSpaces.getState().load(), []);
  useEffect(() => {
    const opened = url ? readMistyLink(url) : undefined;
    if (opened?.kind !== "invite") return;
    useOpenedLink.setState({ url: undefined });
    setWaits(false);
    swap(true);
    setLink(opened.link);
    find(inviteToken(opened.link));
    // Only a link that is opened starts it.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [url]);

  if (invite && waits) {
    const create = (
      <Button
        size="lg"
        label="Create a Space"
        onPress={() => {
          setWaits(false);
          swap(false);
        }}
      />
    );
    return (
      <StepPage
        {...step}
        title={`Your request to join ${invite.spaceName} was sent`}
        line="An admin has to approve it, and then it opens here. Until then you can make a Space of your own."
        actions={
          onSkip ? (
            <ButtonPair>
              {create}
              <Button size="lg" variant="primary" label="Continue" onPress={onSkip} />
            </ButtonPair>
          ) : (
            create
          )
        }
      >
        {null}
      </StepPage>
    );
  }
  if (invite)
    return (
      <StepPage
        {...step}
        onBack={() => setInvite(undefined)}
        icon={
          <SpaceTile
            initials={spaceInitials(invite.spaceName)}
            tone={spaceTone(invite.spaceName)}
            size="xl"
          />
        }
        title={`Join ${invite.spaceName}`}
        line={`${invite.invitedBy} invited you. ${invite.people === 1 ? "1 person is" : `${invite.people} people are`} in it.`}
        actions={
          <Button
            size="lg"
            variant="primary"
            label="Join"
            busy={busy}
            onPress={() => join(invite.token)}
          />
        }
      >
        {problem ? (
          <Text size="meta" tone="danger" className="px-1">
            {problem}
          </Text>
        ) : null}
        {locked && !twoFactor ? (
          <Notice
            message={asksForSecondFactor(invite.spaceName)}
            action={{ label: "Turn on", onPress: () => navigation.navigate("TwoFactor") }}
          />
        ) : null}
      </StepPage>
    );
  if (joining)
    return (
      <StepPage
        {...step}
        onBack={() => swap(false)}
        title="Join a Space"
        line="Paste the invite link someone sent you."
        actions={
          <Button
            size="lg"
            variant="primary"
            label="Continue"
            busy={busy}
            disabled={!token}
            onPress={() => find(token)}
          />
        }
      >
        <Field
          autoFocus
          label="Invite link"
          value={link}
          onChangeText={(text) => {
            setLink(text);
            clear();
          }}
          error={problem}
          keyboardType="url"
          autoCapitalize="none"
          autoCorrect={false}
          spellCheck={false}
          returnKeyType="go"
          onSubmitEditing={() => find(token)}
        />
      </StepPage>
    );
  const create = () =>
    name.trim() && void run(() => client.createSpace(name.trim(), `${once}-${name.trim()}`));
  return (
    <StepPage
      {...step}
      title="Create your Space"
      line="A Space holds the chats, tasks and files you share. It can be just for you."
      actions={
        <ButtonPair>
          <Button
            size="lg"
            label="Join with an invite"
            disabled={busy}
            onPress={() => swap(true)}
          />
          <Button
            size="lg"
            variant="primary"
            label="Create Space"
            busy={busy}
            disabled={!name.trim()}
            onPress={create}
          />
        </ButtonPair>
      }
    >
      <Field
        autoFocus
        label="Name"
        hint="Such as your team or your project"
        value={name}
        onChangeText={(text) => {
          setName(text);
          clear();
        }}
        error={problem}
        maxLength={80}
        returnKeyType="done"
        onSubmitEditing={create}
      />
      <Invitations onJoined={onDone} />
      {children}
    </StepPage>
  );
}
