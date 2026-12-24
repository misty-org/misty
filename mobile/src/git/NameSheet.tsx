import { ConfirmSheet, Field, SwitchRow } from "@misty/ui-native";
import { useState } from "react";
import { View } from "react-native";

export type NameField = { name: string; label: string; hint?: string; value?: string; optional?: boolean; multiline?: boolean };

/** Asks for a few words before something is made, such as a branch's name. */
export function NameSheet<Name extends string>({
  open,
  onClose,
  title,
  body,
  confirm,
  fields,
  toggle,
  onConfirm,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  body?: string;
  confirm: string;
  fields: readonly (NameField & { name: Name })[];
  toggle?: { label: string; on: boolean };
  onConfirm: (words: Record<Name, string>, on: boolean) => unknown;
}) {
  const start = () => Object.fromEntries(fields.map((field) => [field.name, field.value ?? ""])) as Record<Name, string>;
  const [words, setWords] = useState(start);
  const [on, setOn] = useState(toggle?.on ?? false);
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setWords(start());
      setOn(toggle?.on ?? false);
    }
  }
  const trimmed = Object.fromEntries(Object.entries<string>(words).map(([name, value]) => [name, value.trim()])) as Record<Name, string>;
  const ready = fields.every((field) => field.optional || trimmed[field.name]) && fields.some((field) => field.optional || trimmed[field.name] !== field.value);
  return (
    <ConfirmSheet open={open} onClose={onClose} title={title} body={body} confirm={confirm} disabled={!ready} onConfirm={() => onConfirm(trimmed, on)}>
      {(submit) => (
        <>
          {fields.map((field, index) => (
            <Field
              key={field.name}
              label={field.label}
              hint={field.hint}
              value={words[field.name]}
              autoFocus={index === 0}
              autoCapitalize="none"
              autoCorrect={false}
              multiline={field.multiline}
              onSubmitEditing={field.multiline ? undefined : submit}
              onChangeText={(next) => setWords((all) => ({ ...all, [field.name]: next }))}
            />
          ))}
          {toggle ? <View className="-mx-1"><SwitchRow label={toggle.label} on={on} onChange={setOn} /></View> : null}
        </>
      )}
    </ConfirmSheet>
  );
}
