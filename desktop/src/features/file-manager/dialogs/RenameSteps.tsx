import { Checkbox, Field, Input, Label, OptionSelect } from "@misty/ui";
import { useId } from "react";
import type { Steps } from "@/features/files";

type At = "before" | "after";

export interface StepsForm {
  find: string;
  replace: string;
  matchCase: boolean;
  pattern: boolean;
  letters: Steps["letters"];
  prefix: string;
  suffix: string;
  date: "none" | NonNullable<Steps["date"]>["from"];
  dateAt: At;
  numbered: boolean;
  start: string;
  step: string;
  digits: string;
  numberAt: At;
}

export const noSteps: StepsForm = {
  find: "",
  replace: "",
  matchCase: false,
  pattern: false,
  letters: "same",
  prefix: "",
  suffix: "",
  date: "none",
  dateAt: "before",
  numbered: false,
  start: "1",
  step: "1",
  digits: "1",
  numberAt: "after",
};

const whole = (text: string, most: number) =>
  Math.min(most, Math.max(0, Number.parseInt(text, 10) || 0));

const NUMBER_MOST = 1_000_000_000;

export const stepsOf = (form: StepsForm): Steps => ({
  find: form.find,
  replace: form.replace,
  case: form.matchCase,
  pattern: form.pattern,
  letters: form.letters,
  prefix: form.prefix,
  suffix: form.suffix,
  date: form.date === "none" ? null : { from: form.date, at: form.dateAt },
  number: form.numbered
    ? {
        start: whole(form.start, NUMBER_MOST),
        step: whole(form.step, NUMBER_MOST),
        digits: whole(form.digits, 12),
        at: form.numberAt,
      }
    : null,
});

const letterOptions = [
  { value: "same", label: "As they are" },
  { value: "lower", label: "lower case" },
  { value: "upper", label: "UPPER CASE" },
  { value: "title", label: "Title Case" },
  { value: "sentence", label: "Sentence case" },
];

const dateOptions = [
  { value: "none", label: "No date" },
  { value: "modified", label: "Date changed" },
  { value: "created", label: "Date created" },
  { value: "taken", label: "Date taken" },
];

const places = [
  { value: "before", label: "Before name" },
  { value: "after", label: "After name" },
];

function Tick({
  label,
  on,
  onChange,
}: {
  label: string;
  on: boolean;
  onChange(on: boolean): void;
}) {
  const id = useId();
  return (
    <div className="flex items-center gap-2">
      <Checkbox id={id} checked={on} onCheckedChange={(checked) => onChange(checked === true)} />
      <Label htmlFor={id}>{label}</Label>
    </div>
  );
}

/** Several changes to many names at once, done from top to bottom. */
export function RenameSteps({
  form,
  onChange,
}: {
  form: StepsForm;
  onChange(form: StepsForm): void;
}) {
  const set = (change: Partial<StepsForm>) => onChange({ ...form, ...change });
  return (
    <>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Find">
          <Input
            autoFocus
            value={form.find}
            onChange={(event) => set({ find: event.target.value })}
          />
        </Field>
        <Field label="Replace with">
          <Input value={form.replace} onChange={(event) => set({ replace: event.target.value })} />
        </Field>
        <Tick
          label="Match capital letters"
          on={form.matchCase}
          onChange={(matchCase) => set({ matchCase })}
        />
        <Tick label="Use a pattern" on={form.pattern} onChange={(pattern) => set({ pattern })} />
        <Field label="Letters">
          <OptionSelect
            value={form.letters}
            options={letterOptions}
            onValueChange={(letters) => set({ letters: letters as StepsForm["letters"] })}
          />
        </Field>
        <span />
        <Field label="Text before">
          <Input value={form.prefix} onChange={(event) => set({ prefix: event.target.value })} />
        </Field>
        <Field label="Text after">
          <Input value={form.suffix} onChange={(event) => set({ suffix: event.target.value })} />
        </Field>
        <Field label="Date">
          <OptionSelect
            value={form.date}
            options={dateOptions}
            onValueChange={(date) => set({ date: date as StepsForm["date"] })}
          />
        </Field>
        {form.date === "none" ? (
          <span />
        ) : (
          <Field label="Where the date goes">
            <OptionSelect
              value={form.dateAt}
              options={places}
              onValueChange={(at) => set({ dateAt: at as At })}
            />
          </Field>
        )}
      </div>
      <Tick
        label="Number the names"
        on={form.numbered}
        onChange={(numbered) => set({ numbered })}
      />
      {form.numbered ? (
        <div className="grid grid-cols-2 gap-3">
          <Field label="Start numbers at">
            <Input
              inputMode="numeric"
              value={form.start}
              onChange={(event) => set({ start: event.target.value })}
            />
          </Field>
          <Field label="Count up by">
            <Input
              inputMode="numeric"
              value={form.step}
              onChange={(event) => set({ step: event.target.value })}
            />
          </Field>
          <Field label="Digits">
            <Input
              inputMode="numeric"
              value={form.digits}
              onChange={(event) => set({ digits: event.target.value })}
            />
          </Field>
          <Field label="Where the number goes">
            <OptionSelect
              value={form.numberAt}
              options={places}
              onValueChange={(at) => set({ numberAt: at as At })}
            />
          </Field>
        </div>
      ) : null}
    </>
  );
}
