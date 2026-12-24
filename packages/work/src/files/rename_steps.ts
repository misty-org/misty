export type At = "before" | "after";

/** Several changes to one name, done from top to bottom. The computer's Files takes them as they are. */
export interface Steps {
  find: string;
  replace: string;
  /** Tells capitals from small letters. */
  case: boolean;
  /** Reads what to find as a pattern. */
  pattern: boolean;
  letters: "same" | "lower" | "upper" | "title" | "sentence";
  prefix: string;
  suffix: string;
  date: { from: "modified" | "created" | "taken"; at: At } | null;
  number: { start: number; step: number; digits: number; at: At } | null;
}

export type RenameRule =
  | { kind: "format"; base: string; start: number; at: At }
  | { kind: "steps"; steps: Steps; typed: { path: string; name: string }[] };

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

export const letterOptions = [
  { value: "same", label: "As they are" },
  { value: "lower", label: "lower case" },
  { value: "upper", label: "UPPER CASE" },
  { value: "title", label: "Title Case" },
  { value: "sentence", label: "Sentence case" },
];

export const dateOptions = [
  { value: "none", label: "No date" },
  { value: "modified", label: "Date changed" },
  { value: "created", label: "Date created" },
  { value: "taken", label: "Date taken" },
];

export const places = [
  { value: "before", label: "Before name" },
  { value: "after", label: "After name" },
];
