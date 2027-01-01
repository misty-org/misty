import { Button, SettingsRow, Textarea } from "@misty-ui/desktop";
import type { DraftPolicyFields } from "./policyDraft";

export function PolicyEditorFields({
  draft,
  disabled,
  isRepo,
  dirty,
  saveLabel,
  onChange,
  onDiscard,
  onSave,
}: {
  draft: DraftPolicyFields;
  disabled: boolean;
  isRepo: boolean;
  dirty: boolean;
  saveLabel: string;
  onChange: (next: DraftPolicyFields) => void;
  onDiscard: () => void;
  onSave: () => void;
}) {
  const patch = (key: keyof DraftPolicyFields, value: string) =>
    onChange({ ...draft, [key]: value });

  return (
    <div className="flex flex-col gap-3">
      <SettingsRow
        stacked
        label="Environment"
        description={
          isRepo
            ? "Context about this repository's tooling and staging services (advisory only)."
            : "Context about your computer, trusted repos, hosts, and local services."
        }
      >
        <Textarea
          aria-label="Environment"
          className="w-full"
          rows={3}
          placeholder="Such as: Local dev machine running Docker and postgres on localhost:5432."
          value={draft.environment}
          disabled={disabled}
          onChange={(event) => patch("environment", event.target.value)}
        />
      </SettingsRow>

      <SettingsRow
        stacked
        label="Always allow"
        description={
          isRepo
            ? "One rule per line. Ignored in repository files because repos can only add restrictions."
            : "One rule per line. Routine actions to approve without asking, unless a guardrail or stricter rule applies."
        }
      >
        <Textarea
          aria-label="Always allow"
          className="w-full"
          rows={3}
          placeholder="Such as: Run `cargo check` and `npm test`"
          value={draft.alwaysAllow}
          disabled={disabled}
          onChange={(event) => patch("alwaysAllow", event.target.value)}
        />
      </SettingsRow>

      <SettingsRow
        stacked
        label="Ask first"
        description="One rule per line. Actions that should always pause for your approval."
      >
        <Textarea
          aria-label="Ask first"
          className="w-full"
          rows={3}
          placeholder="Such as: Run database migrations or publish packages"
          value={draft.askFirst}
          disabled={disabled}
          onChange={(event) => patch("askFirst", event.target.value)}
        />
      </SettingsRow>

      <SettingsRow
        stacked
        label="Never allow"
        description="One rule per line. Security boundaries that are immediately denied and never auto-approved."
      >
        <Textarea
          aria-label="Never allow"
          className="w-full"
          rows={3}
          placeholder="Such as: Deploy to production or modify release tags"
          value={draft.neverAllow}
          disabled={disabled}
          onChange={(event) => patch("neverAllow", event.target.value)}
        />
      </SettingsRow>

      <SettingsRow
        stacked
        label="Notes"
        description="Additional plain-language guidance for the judge."
      >
        <Textarea
          aria-label="Notes"
          className="w-full"
          rows={2}
          placeholder="Such as: Ask before installing new dependencies."
          value={draft.notes}
          disabled={disabled}
          onChange={(event) => patch("notes", event.target.value)}
        />
      </SettingsRow>

      <div className="flex items-center justify-end gap-2">
        <Button variant="secondary" disabled={disabled || !dirty} onClick={onDiscard}>
          Discard
        </Button>
        <Button variant="primary" disabled={disabled || !dirty} onClick={onSave}>
          {saveLabel}
        </Button>
      </div>
    </div>
  );
}
