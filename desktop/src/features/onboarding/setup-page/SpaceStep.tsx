import { useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { inviteToken, useSpacesStore } from "@/features/spaces";
import { Button, Field, Input, StepPage, type StepPageProps } from "@misty/ui";

/** Makes the person's first Space, or takes them to someone else's. */
export function SpaceStep({
  page,
  current,
  onDone,
}: {
  page: Pick<StepPageProps, "label" | "steps" | "current">;
  /** Whether setup still belongs to the account and window it started in. */
  current(): boolean;
  onDone(): void;
}) {
  const navigate = useNavigate();
  const createSpace = useSpacesStore((state) => state.createSpace);
  const [joining, setJoining] = useState(false);
  const [name, setName] = useState("");
  const [link, setLink] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const lock = useRef(false);

  const swap = (next: boolean) => {
    setError("");
    setJoining(next);
  };

  const join = () => {
    const token = inviteToken(link);
    if (!token) {
      setError("That isn't an invite link.");
      return;
    }
    navigate(`/invite/${encodeURIComponent(token)}`);
  };

  const create = async () => {
    if (!name.trim() || lock.current || !current()) return;
    lock.current = true;
    setBusy(true);
    setError("");
    try {
      await createSpace({ name: name.trim() });
      if (current()) onDone();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The Space couldn't be made. Try again.");
    } finally {
      lock.current = false;
      setBusy(false);
    }
  };

  if (joining)
    return (
      <StepPage
        {...page}
        key="join"
        onBack={() => swap(false)}
        title="Join a Space"
        line="Paste the invite link someone sent you."
        actions={
          <Button variant="primary" size="lg" disabled={!link.trim()} onClick={join}>
            Continue
          </Button>
        }
      >
        <Field label="Invite link" error={error}>
          <Input
            autoFocus
            value={link}
            onChange={(event) => {
              setLink(event.target.value);
              setError("");
            }}
            onKeyDown={(event) => {
              if (event.key === "Enter" && link.trim()) join();
            }}
          />
        </Field>
      </StepPage>
    );

  return (
    <StepPage
      {...page}
      key="create"
      title="Create your Space"
      line="A Space holds the chats, tasks and files you share. It can be just for you."
      actions={
        <>
          <Button size="lg" disabled={busy} onClick={() => swap(true)}>
            Join with an invite
          </Button>
          <Button
            variant="primary"
            size="lg"
            disabled={busy || !name.trim()}
            onClick={() => void create()}
          >
            Create Space
          </Button>
        </>
      }
    >
      <Field label="Name" hint="Such as your team or your project" error={error}>
        <Input
          autoFocus
          disabled={busy}
          maxLength={64}
          value={name}
          onChange={(event) => {
            setName(event.target.value);
            setError("");
          }}
          onKeyDown={(event) => {
            if (event.key === "Enter") void create();
          }}
        />
      </Field>
    </StepPage>
  );
}
