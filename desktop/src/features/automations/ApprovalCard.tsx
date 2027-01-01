import { useState } from "react";
import { Folder } from "lucide-react";
import { Button, Field, Input, ListRow, Surface, Switch, Text, Textarea } from "@misty-ui/desktop";
import type { RunAnswer } from "@misty/agent-kit/build/triggers";
import type { InputField } from "@misty/agent-kit/workflows";
import { askHost, attempt, type Question } from "./workflowHost";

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
  const send = async (given: RunAnswer) => {
    setBusy(true);
    await attempt(() => askHost("answer", { run, key: question.key, answer: given }));
    setBusy(false);
  };
  const answer = (approved: boolean) => send({ approved, note, values });
  if (question.kind === "folder")
    return (
      <Surface
        tone="card"
        edge="hairline"
        radius="lg"
        state="waiting"
        className="flex flex-col gap-3 p-3"
      >
        <Text size="control" wrap>
          {question.message}
        </Text>
        {question.display ? (
          <Text size="meta" tone="muted" wrap>
            {question.display}
          </Text>
        ) : null}
        <div className="flex flex-col">
          {(question.folders ?? []).map(({ path, name }) => (
            <ListRow
              key={path}
              leading={Folder}
              label={name}
              description={path}
              disabled={busy}
              onOpen={() => void send({ folder: path })}
            />
          ))}
        </div>
        <div className="flex justify-end">
          <Button
            variant="secondary"
            disabled={busy}
            onClick={() => void attempt(() => askHost("cancel", { run }))}
          >
            Don’t start it
          </Button>
        </div>
      </Surface>
    );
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
      {question.display ? (
        <Text size="meta" tone="muted" wrap className="whitespace-pre-wrap break-words">
          {question.display}
        </Text>
      ) : null}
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
