import { useEffect, useState } from "react";
import {
  Button,
  Checkbox,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  Input,
  PaneLoading,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
} from "@misty/ui";
import { useSpacesStore } from "@/features/spaces";
import { threadAPI } from "./thread_api";

export interface NewThreadChoice {
  title: string;
  open: boolean;
  members: string[];
}

export function NewThreadDialog({
  spaceId,
  projectId,
  me,
  initialTitle = "",
  onCreate,
  onClose,
}: {
  spaceId: string;
  projectId: string;
  me: string;
  initialTitle?: string;
  onCreate(choice: NewThreadChoice): Promise<unknown>;
  onClose(): void;
}) {
  const [title, setTitle] = useState(initialTitle);
  const [kind, setKind] = useState<"open" | "closed">("open");
  const [picked, setPicked] = useState<string[]>([]);
  const [readers, setReaders] = useState<string[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const members = useSpacesStore((state) => state.membersBySpace[spaceId]);
  useEffect(() => {
    if (kind !== "closed" || readers) return;
    let live = true;
    void threadAPI
      .projectMembers(spaceId, projectId)
      .then((answer) => {
        if (live) setReaders(answer.members.map((member) => member.user_id));
      })
      .catch(() => {
        if (live) setReaders([]);
      });
    return () => {
      live = false;
    };
  }, [kind, readers, spaceId, projectId]);
  const people = (members ?? []).filter(
    (member) => member.user_id !== me && (readers ?? []).includes(member.user_id),
  );
  const create = async () => {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      await onCreate({ title: title.trim(), open: kind === "open", members: picked });
      onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
      setBusy(false);
    }
  };
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !busy) onClose();
      }}
    >
      <DialogContent size="sm" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>New thread</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <RowGroupStack>
            <Field label="Name">
              <Input
                autoFocus
                value={title}
                disabled={busy}
                onChange={(event) => setTitle(event.target.value)}
              />
            </Field>
            <ChoiceGroup
              label="Who can read it"
              value={kind}
              fill
              onChange={setKind}
              options={[
                { value: "open", label: "Everyone in the channel" },
                { value: "closed", label: "Only who you pick" },
              ]}
            />
            {kind === "closed" ? (
              readers === null ? (
                <PaneLoading label="Loading the channel's people" inline />
              ) : (
                <SettingsSection title="People">
                  {people.map((member) => (
                    <SettingsRow key={member.user_id} label={member.name}>
                      <Checkbox
                        aria-label={member.name}
                        checked={picked.includes(member.user_id)}
                        onCheckedChange={(checked) =>
                          setPicked((list) =>
                            checked
                              ? [...list, member.user_id]
                              : list.filter((id) => id !== member.user_id),
                          )
                        }
                      />
                    </SettingsRow>
                  ))}
                </SettingsSection>
              )
            ) : null}
            {error ? <FieldError message={error} /> : null}
          </RowGroupStack>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={busy} onClick={() => void create()}>
            Create
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
