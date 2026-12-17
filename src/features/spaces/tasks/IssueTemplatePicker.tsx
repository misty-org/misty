// T3 Code IssueTemplateList (MIT © 2026 T3 Tools Inc.). Keep repository text
// inert here. The existing preview action handles Markdown in the draft.
import { Button, FieldError, OptionSelect, Spinner, Text } from "@misty/ui";
import type { IssueTemplate, IssueTemplates } from "./issue_templates";

export function IssueTemplatePicker({
  page,
  failed,
  selected,
  busy,
  pick,
  reload,
}: {
  page?: IssueTemplates;
  failed: string;
  selected?: IssueTemplate;
  busy: boolean;
  pick: (next?: IssueTemplate) => void;
  reload: () => void;
}) {
  if (failed)
    return (
      <div className="grid justify-items-start gap-2">
        <FieldError message={failed} />
        <Button size="sm" onClick={reload} disabled={busy}>
          Reload templates
        </Button>
      </div>
    );
  if (!page) return <Spinner label="Checking GitHub issue templates" />;
  const required = !page.blankIssuesEnabled;
  if (required && !page.templates.length)
    return (
      <FieldError message="This repository requires an issue template, but none are available." />
    );
  return (
    <div className="grid min-w-0 gap-1">
      <Text size="meta" tone="muted">
        Posting as @{page.viewer}
      </Text>
      {!!page.templates.length && (
        <>
          <OptionSelect
            aria-label="Issue template"
            value={selected ? "template/" + selected.key : required ? "choose" : "blank"}
            disabled={busy}
            onValueChange={(next) => {
              if (next === "blank" && !required) pick();
              else {
                const option = page.templates.find((t) => "template/" + t.key === next);
                if (option) pick(option);
              }
            }}
            options={[
              required
                ? { value: "choose", label: "Choose a required template", disabled: true }
                : { value: "blank", label: "Blank issue" },
              ...page.templates.map((t) => ({ value: "template/" + t.key, label: t.name })),
            ]}
          />
          {selected?.about && (
            <Text tone="muted" size="meta" className="break-words">
              {selected.about}
            </Text>
          )}
        </>
      )}
    </div>
  );
}
