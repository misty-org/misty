import { useState } from "react";
import { Input, Textarea } from "@misty-ui/desktop";

/** A field that saves itself when it is left, or on Enter when it is one line. */
export function SelfSavingText({
  label,
  value,
  lines = 1,
  placeholder,
  onSave,
}: {
  label: string;
  value: string;
  lines?: number;
  placeholder?: string;
  onSave(value: string): void;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const leave = () => {
    const next = draft?.trim();
    setDraft(null);
    if (next !== undefined && next !== value.trim() && (next || lines > 1)) onSave(next);
  };
  const shared = {
    "aria-label": label,
    placeholder,
    value: draft ?? value,
    onBlur: leave,
  };
  return lines > 1 ? (
    <Textarea rows={lines} {...shared} onChange={(event) => setDraft(event.target.value)} />
  ) : (
    <Input
      {...shared}
      onChange={(event) => setDraft(event.target.value)}
      onKeyDown={(event) => {
        if (event.key === "Enter") event.currentTarget.blur();
        if (event.key === "Escape") setDraft(null);
      }}
    />
  );
}
