import { useState } from "react";
import { Button, Field, Input, Surface, Switch, Text, Textarea } from "@misty/ui";
import type { InputField } from "@misty/workflows";
import { askHost, attempt, type Question } from "./workflow_host";

/** The fields a workflow or an approval asks for, as the person fills them in. */
export function GivenFields({
  fields,
  values,
  onChange,
}: {
  fields: readonly InputField[];
  values: Record<string, unknown>;
  onChange(values: Record<string, unknown>): void;
}) {
  return fields.map((field) => {
    const value = values[field.name] ?? field.value ?? "";
    const set = (next: unknown) => onChange({ ...values, [field.name]: next });
    if (field.type === "boolean")
      return (
        <Field key={field.name} label={field.name} hint={field.description} layout="inline">
          <Switch checked={value === true || value === "true"} onCheckedChange={set} />
        </Field>
      );
    const long = field.type === "json" || field.type === "list" || field.type === "text";
    return (
      <Field key={field.name} label={field.name} hint={field.description} wide={long}>
        {long ? (
          <Textarea
            rows={field.type === "text" ? 2 : 4}
            variant={field.type === "text" ? "default" : "code"}
            value={String(value)}
            onChange={(event) => set(event.target.value)}
          />
        ) : (
          <Input
            type={field.type === "number" ? "number" : "text"}
            value={String(value)}
            onChange={(event) => set(event.target.value)}
          />
        )}
      </Field>
    );
  });
}

/** What a run waits for: read it, fill in what it asks for, and let it go on or stop it. */
export function ApprovalCard({ run, question }: { run: string; question: Question }) {
  const [values, setValues] = useState<Record<string, unknown>>({});
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  const answer = async (approved: boolean) => {
    setBusy(true);
    await attempt(() =>
      askHost("answer", { run, key: question.key, answer: { approved, note, values } }),
    );
    setBusy(false);
  };
  return (
    <Surface
      tone="card"
      edge="hairline"
      radius="lg"
      state="waiting"
      className="flex flex-col gap-3 p-3"
    >
      <Text size="control" wrap className="whitespace-pre-wrap">
        {question.message || "It asks whether to go on."}
      </Text>
      <GivenFields fields={question.fields ?? []} values={values} onChange={setValues} />
      <Textarea
        aria-label="Note"
        rows={1}
        placeholder="Add a note"
        value={note}
        onChange={(event) => setNote(event.target.value)}
      />
      <div className="flex justify-end gap-2">
        <Button variant="secondary" disabled={busy} onClick={() => void answer(false)}>
          Reject
        </Button>
        <Button variant="primary" disabled={busy} onClick={() => void answer(true)}>
          Approve
        </Button>
      </div>
    </Surface>
  );
}
