import { Field } from "@misty-ui/mobile";
import { useEffect, useRef, useState } from "react";

/** A field that saves itself when it is left, also when that is by leaving its page. */
export function SavingField({
  label,
  hint,
  value,
  multiline,
  optional,
  number,
  limit,
  onSave,
}: {
  label: string;
  hint?: string;
  value: string;
  multiline?: boolean;
  /** It can be emptied. */ optional?: boolean;
  number?: boolean;
  limit?: number;
  onSave: (value: string) => void;
}) {
  const [draft, setDraft] = useState<string>();
  const typed = useRef<string>(undefined);
  const write = (text: string | undefined) => {
    typed.current = text;
    setDraft(text);
  };
  const leave = () => {
    const next = typed.current?.trim();
    write(undefined);
    // Several lines can be emptied, and one line is a name that something has to have.
    if (next !== undefined && next !== value.trim() && (next || multiline || optional))
      onSave(next);
  };
  const left = useRef(leave);
  useEffect(() => {
    left.current = leave;
  });
  useEffect(() => () => left.current(), []);
  return (
    <Field
      label={label}
      hint={hint}
      keyboardType={number ? "decimal-pad" : undefined}
      value={draft ?? value}
      multiline={multiline}
      maxLength={limit}
      returnKeyType={multiline ? "default" : "done"}
      className={multiline ? "max-h-52" : undefined}
      onChangeText={write}
      onBlur={leave}
    />
  );
}
