import { Field, Textarea } from "@misty-ui/desktop";
import { readSteps } from "@misty/live/spaces/sharedWorkspaces";

/** What a new checkout needs, one program on each line. */
export function SetupStepsField({
  value,
  onChange,
}: {
  value: string;
  onChange(value: string): void;
}) {
  const { wrong } = readSteps(value);
  return (
    <Field
      label="Setup steps"
      hint="One program on each line, such as npm ci. Everyone sees them before they run."
      error={
        wrong ? `“${wrong}” can’t run as one program. Put each one on its own line.` : undefined
      }
    >
      <Textarea
        variant="code"
        rows={3}
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
    </Field>
  );
}
