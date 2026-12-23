import { useState } from "react";
import {
  Button,
  Checkbox,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  OptionSelect,
  SettingsRow,
  SettingsSection,
  Switch,
  Text,
  Textarea,
} from "@misty/ui";
import {
  fieldFrom,
  fieldKindNames,
  fieldProblem,
  isChoice,
  kindsFor,
  optionLines,
} from "@misty/work/tasks/task_fields";
import { shortNameLimit, type FieldKind, type ProjectField } from "@misty/work/tasks/task_types";

export function FieldDialog({
  start,
  onSave,
  onClose,
}: {
  start?: ProjectField;
  onSave(field: Omit<ProjectField, "position">): Promise<unknown>;
  onClose(): void;
}) {
  const [name, setName] = useState(start?.name ?? "");
  const [kind, setKind] = useState<FieldKind>(start?.kind ?? "text");
  const [options, setOptions] = useState((start?.options ?? []).join("\n"));
  const [hidden, setHidden] = useState<string[]>(start?.hidden_options ?? []);
  const [required, setRequired] = useState(start?.required ?? false);
  const [fallback, setFallback] = useState(start?.default_value ?? "");
  const [error, setError] = useState("");
  const draft = { name, kind, options, hidden, required, fallback };
  const choice = isChoice(kind);
  const list = optionLines(options);
  const kindsAllowed = kindsFor(start);
  const save = async () => {
    if (!name.trim()) return;
    const problem = fieldProblem(draft);
    if (problem) {
      setError(problem);
      return;
    }
    try {
      await onSave(fieldFrom(draft, start));
      onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The field couldn't be saved.");
    }
  };
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent size="lg">
        <DialogHeader>
          <DialogTitle>{start ? `Edit ${start.name}` : "New field"}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <div className="grid grid-cols-2 gap-3">
            <Field label="Name">
              <Input
                autoFocus
                value={name}
                maxLength={shortNameLimit}
                onChange={(event) => setName(event.target.value)}
              />
            </Field>
            <Field label="Type">
              <OptionSelect
                value={kind}
                disabled={kindsAllowed.length === 1}
                onValueChange={(value) => setKind(value as FieldKind)}
                options={kindsAllowed.map((value) => ({ value, label: fieldKindNames[value] }))}
              />
            </Field>
          </div>
          {choice ? (
            <Field label="Options, one a line">
              <Textarea
                rows={5}
                value={options}
                onChange={(event) => setOptions(event.target.value)}
              />
            </Field>
          ) : null}
          {choice && list.length ? (
            <SettingsSection title="Offered on new picks">
              {list.map((option) => (
                <SettingsRow key={option} label={option}>
                  <Switch
                    aria-label={`Offer ${option}`}
                    checked={!hidden.includes(option)}
                    onCheckedChange={(on) =>
                      setHidden((previous) =>
                        on ? previous.filter((item) => item !== option) : [...previous, option],
                      )
                    }
                  />
                </SettingsRow>
              ))}
            </SettingsSection>
          ) : null}
          <div className="grid grid-cols-2 gap-3">
            <Field label="Default">
              {choice ? (
                <OptionSelect
                  value={fallback}
                  onValueChange={setFallback}
                  options={[
                    { value: "", label: "None" },
                    ...list.map((option) => ({
                      value: kind === "multiselect" ? JSON.stringify([option]) : option,
                      label: option,
                    })),
                  ]}
                />
              ) : kind === "checkbox" ? (
                <OptionSelect
                  value={fallback}
                  onValueChange={setFallback}
                  options={[
                    { value: "", label: "None" },
                    { value: "true", label: "Checked" },
                    { value: "false", label: "Unchecked" },
                  ]}
                />
              ) : (
                <Input
                  value={fallback}
                  placeholder={kind === "date" ? "YYYY-MM-DD" : undefined}
                  inputMode={kind === "number" ? "decimal" : undefined}
                  onChange={(event) => setFallback(event.target.value)}
                />
              )}
            </Field>
            <Field label="Required">
              <Checkbox
                checked={required}
                onCheckedChange={(on) => setRequired(on === true)}
                aria-label="Required"
              />
            </Field>
          </div>
          {error ? (
            <Text size="meta" tone="danger" wrap>
              {error}
            </Text>
          ) : null}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!name.trim()} onClick={() => void save()}>
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
