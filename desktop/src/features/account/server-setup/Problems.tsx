import { FieldError, SettingsRow, SettingsSection, StateMark } from "@misty-ui/desktop";
import type { ServerWizardProblem } from "./serverWizard";

/** What a check found wrong, each with how to fix it. */
export function Problems({
  problems = [],
  error = "",
}: {
  problems?: readonly ServerWizardProblem[];
  error?: string;
}) {
  return (
    <div role="alert" className="grid gap-2 empty:hidden">
      <FieldError message={error} />
      {problems.length ? (
        <SettingsSection title="To fix">
          {problems.map((problem) => (
            <SettingsRow
              key={`${problem.what}\n${problem.fix}`}
              leading={<StateMark kind="failed" label="Not right yet" />}
              label={problem.what}
              description={problem.fix || undefined}
            />
          ))}
        </SettingsSection>
      ) : null}
    </div>
  );
}
