import { ConfirmSheet, Field } from "@misty/ui-native";
import { useState } from "react";

/** Asks for a name: of something new, or another one for something that has one. */
export function NameSheet({
  open,
  onClose,
  title,
  start = "",
  confirm,
  placeholder,
  limit = 80,
  onConfirm,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  start?: string;
  confirm: string;
  placeholder?: string;
  limit?: number;
  onConfirm: (name: string) => Promise<unknown>;
}) {
  const [name, setName] = useState(start);
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setName(start);
  }
  const typed = name.trim();
  return (
    <ConfirmSheet open={open} onClose={onClose} title={title} confirm={confirm} disabled={!typed || typed === start} onConfirm={() => onConfirm(typed)}>
      {(submit) => <Field label="Name" value={name} onChangeText={setName} placeholder={placeholder} maxLength={limit} autoFocus selectTextOnFocus returnKeyType="done" onSubmitEditing={submit} />}
    </ConfirmSheet>
  );
}
