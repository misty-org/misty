import { spaceInitials, spaceTone } from "@misty/work/spaces/space_face";
import { Button, ButtonPair, Field, SpaceTile, StepPage, Text } from "@misty/ui-native";
import { useState } from "react";
import { inviteToken } from "@/account/rules";
import { useAttempt } from "@/account/use_attempt";
import { client } from "@/model/account_store";
import type { Invite } from "@/model/account_types";
import type { StepProps } from "./SetupScreen";

/** Makes the person's first Space, or lets them into someone else's. */
export function SpaceStep({ onDone, ...step }: StepProps) {
  const [joining, setJoining] = useState(false);
  const [name, setName] = useState("");
  const [link, setLink] = useState("");
  const [invite, setInvite] = useState<Invite>();
  const [waits, setWaits] = useState(false);
  const { busy, problem, attempt, clear } = useAttempt();
  const token = inviteToken(link);
  const [once] = useState(() => `phone-${Date.now()}-${Math.random().toString(36).slice(2)}`);
  const run = async (act: () => Promise<unknown>) => (await attempt(act)) && onDone();
  const swap = (next: boolean) => {
    clear();
    setInvite(undefined);
    setJoining(next);
  };

  if (invite && waits)
    return (
      <StepPage
        {...step}
        title={`Your request to join ${invite.spaceName} was sent`}
        line="An admin has to approve it. Until then you can go on, or make a Space of your own."
        actions={
          <ButtonPair>
            <Button size="lg" label="Create a Space" onPress={() => { setWaits(false); swap(false); }} />
            <Button size="lg" variant="primary" label="Continue" onPress={onDone} />
          </ButtonPair>
        }
      >
        {null}
      </StepPage>
    );
  if (invite)
    return (
      <StepPage
        {...step}
        onBack={() => setInvite(undefined)}
        icon={<SpaceTile initials={spaceInitials(invite.spaceName)} tone={spaceTone(invite.spaceName)} size="xl" />}
        title={`Join ${invite.spaceName}`}
        line={`${invite.invitedBy} invited you. ${invite.people === 1 ? "1 person is" : `${invite.people} people are`} in it.`}
        actions={<Button size="lg" variant="primary" label="Join" busy={busy} onPress={() => void attempt(async () => ((await client.join(invite.token)) === "waits" ? setWaits(true) : onDone()))} />}
      >
        {problem ? <Text size="meta" tone="danger" className="px-1">{problem}</Text> : null}
      </StepPage>
    );
  if (joining) {
    const find = () => token && void attempt(async () => setInvite(await client.invite(token)));
    return (
      <StepPage
        {...step}
        onBack={() => swap(false)}
        title="Join a Space"
        line="Paste the invite link someone sent you."
        actions={<Button size="lg" variant="primary" label="Continue" busy={busy} disabled={!token} onPress={find} />}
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
          onSubmitEditing={find}
        />
      </StepPage>
    );
  }
  const create = () => name.trim() && void run(() => client.createSpace(name.trim(), `${once}-${name.trim()}`));
  return (
    <StepPage
      {...step}
      title="Create your Space"
      line="A Space holds the chats, tasks and files you share. It can be just for you."
      actions={
        <ButtonPair>
          <Button size="lg" label="Join with an invite" disabled={busy} onPress={() => swap(true)} />
          <Button size="lg" variant="primary" label="Create Space" busy={busy} disabled={!name.trim()} onPress={create} />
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
    </StepPage>
  );
}
