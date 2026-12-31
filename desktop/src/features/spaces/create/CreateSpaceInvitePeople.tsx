import { Plus, X } from "lucide-react";
import type { SpacePerson } from "@/features/spaces/api/dto/entities";
import { inviteEmail } from "./useCreateSpaceDialog";
import { avatarColorClass, avatarInkClass } from "@/shared/lib/avatarPalette";
import {
  Avatar,
  AvatarFallback,
  Checkbox,
  Field,
  IconButton,
  Input,
  ListRow,
  RowGroup,
  cn,
} from "@misty-ui/desktop";

function initials(label: string) {
  const words = label
    .trim()
    .split(/[\s@.]+/)
    .filter(Boolean);
  if (!words.length) return "?";
  if (words.length === 1) return words[0].slice(0, 2).toUpperCase();
  return `${words[0][0]}${words[1][0]}`.toUpperCase();
}

function PersonAvatar({ label }: { label: string }) {
  return (
    <Avatar size="sm">
      <AvatarFallback className={cn("text-micro", avatarColorClass(label), avatarInkClass)}>
        {initials(label)}
      </AvatarFallback>
    </Avatar>
  );
}

/** Who gets an invitation: an email typed at the top, then the people you know and the emails added. */
export function CreateSpaceInvitePeople({
  people,
  invites,
  draft,
  error,
  disabled,
  onChange,
  onDraft,
}: {
  people: SpacePerson[];
  invites: string[];
  /** What is typed and not added yet. Creating the Space invites it too. */
  draft: string;
  error?: string;
  disabled: boolean;
  onChange: (invites: string[]) => void;
  onDraft: (draft: string) => void;
}) {
  const known = new Set(people.map((person) => person.email.toLowerCase()));
  const extra = invites.filter((email) => !known.has(email));
  const toggle = (email: string) =>
    onChange(
      invites.includes(email) ? invites.filter((item) => item !== email) : [...invites, email],
    );
  const email = inviteEmail(draft);
  const add = () => {
    if (!email) return;
    if (!invites.includes(email)) onChange([...invites, email]);
    onDraft("");
  };

  return (
    <div className="grid gap-2">
      <Field
        label="Invite people (optional)"
        hint="They get an invitation once the Space is made."
        error={error || undefined}
      >
        <EmailInput
          value={draft}
          ready={Boolean(email)}
          disabled={disabled}
          onChange={onDraft}
          onAdd={add}
        />
      </Field>
      {people.length || extra.length ? (
        <RowGroup as="ul" aria-label="People to invite" className="max-h-48 overflow-y-auto">
          {extra.map((email) => (
            <li key={email}>
              <ListRow
                label={email}
                leading={<PersonAvatar label={email} />}
                trailing={
                  <IconButton
                    size="sm"
                    label={`Remove ${email}`}
                    disabled={disabled}
                    onClick={() => toggle(email)}
                  >
                    <X />
                  </IconButton>
                }
              />
            </li>
          ))}
          {people.map((person) => {
            const email = person.email.toLowerCase();
            const label = person.name || person.email;
            return (
              <li key={person.user_id}>
                <ListRow
                  label={label}
                  description={person.name ? person.email : undefined}
                  leading={<PersonAvatar label={label} />}
                  trailing={
                    <Checkbox
                      aria-label={`Invite ${label}`}
                      checked={invites.includes(email)}
                      disabled={disabled}
                      onCheckedChange={() => toggle(email)}
                    />
                  }
                  onOpen={disabled ? undefined : () => toggle(email)}
                />
              </li>
            );
          })}
        </RowGroup>
      ) : null}
    </div>
  );
}

/** An email box whose Add stands inside it once there is a whole address, so the box keeps its width. */
function EmailInput({
  value,
  ready,
  onChange,
  onAdd,
  ...field
}: {
  value: string;
  ready: boolean;
  disabled: boolean;
  onChange: (value: string) => void;
  onAdd: () => void;
  id?: string;
  "aria-describedby"?: string;
  "aria-invalid"?: boolean | "true" | "false";
}) {
  return (
    <div className="relative">
      <Input
        {...field}
        // Not type="email": the browser's own message would stand in front of Misty's.
        inputMode="email"
        autoComplete="off"
        autoCapitalize="none"
        spellCheck={false}
        value={value}
        placeholder="name@example.com"
        className={ready ? "pr-8" : undefined}
        onChange={(event) => onChange(event.target.value)}
        onKeyDown={(event) => {
          if (event.key !== "Enter" || event.nativeEvent.isComposing || !ready) return;
          event.preventDefault();
          onAdd();
        }}
      />
      {ready ? (
        <span className="absolute inset-y-0 right-0 flex items-center">
          <IconButton label="Add" disabled={field.disabled} onClick={onAdd}>
            <Plus aria-hidden="true" />
          </IconButton>
        </span>
      ) : null}
    </div>
  );
}
