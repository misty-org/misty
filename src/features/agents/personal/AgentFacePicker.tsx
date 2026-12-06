import { useState } from "react";
import type { AgentProfile, AgentProfileInput } from "@/shared/schemas";
import { Button, FaceEdit, hasMark } from "@misty/ui";
import { reactionPicker } from "@/shared/lib/reaction_picker";
import { AgentAvatar } from "./AgentAvatar";

const faceKeys = ["kind", "persona", "division", "emoji"];

const keptAvatar = (avatar: AgentProfileInput["avatar"]) =>
  Object.fromEntries(Object.entries(avatar ?? {}).filter(([key]) => !faceKeys.includes(key)));

export function AgentFacePicker({
  profile,
  name,
  avatar,
  disabled,
  onChange,
}: {
  profile?: AgentProfile;
  name: string;
  avatar: AgentProfileInput["avatar"];
  disabled: boolean;
  onChange(avatar: AgentProfileInput["avatar"]): void;
}) {
  const [open, setOpen] = useState(false);
  const Picker = disabled ? null : reactionPicker();
  const chosen = Object.keys(avatar ?? {}).length > 0;
  const engineLogo = Boolean(profile?.engine && hasMark(`engine:${profile.engine}`));
  const face = (
    <span className="relative inline-flex">
      <AgentAvatar agent={{ ...profile, name: name || "Agent", avatar } as AgentProfile} large />
      {Picker ? <FaceEdit label="Change face" onEdit={() => setOpen(true)} /> : null}
    </span>
  );
  return (
    <div className="grid justify-items-center gap-2">
      {Picker ? (
        <Picker
          open={open}
          onOpenChange={setOpen}
          anchor={face}
          onSelect={(emoji) => {
            onChange({ ...keptAvatar(avatar), emoji });
            setOpen(false);
          }}
        />
      ) : (
        face
      )}
      {Picker && chosen ? (
        <Button type="button" variant="quiet" size="sm" onClick={() => onChange({})}>
          {engineLogo ? "Use engine logo" : "Use initials"}
        </Button>
      ) : null}
    </div>
  );
}
