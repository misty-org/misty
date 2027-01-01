import { useEffect, useState } from "react";
import {
  Button,
  CodeBlock,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  Input,
  Switch,
  Text,
  Textarea,
} from "@misty-ui/desktop";
import { errorText } from "@shared/lib/format";
import { scanTeamSkillContent } from "@features/settings/extensions/teamExtensions";
import type { SpaceTeamSkill, SpaceTeamSkillInput } from "@features/spaces/team-environment";

export interface TeamSkillDraft {
  id?: string;
  slug: string;
  name: string;
  description: string;
  version: string;
  content_markdown: string;
  enabled: boolean;
}

export function TeamSkillDialog({
  open,
  onOpenChange,
  initial,
  readOnly = false,
  onSubmit,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  initial: TeamSkillDraft | null;
  readOnly?: boolean;
  onSubmit: (input: SpaceTeamSkillInput, existingId?: string) => Promise<void>;
}) {
  const [name, setName] = useState("");
  const [slug, setSlug] = useState("");
  const [description, setDescription] = useState("");
  const [version, setVersion] = useState("1.0.0");
  const [markdown, setMarkdown] = useState("");
  const [enabled, setEnabled] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open || !initial) return;
    setName(initial.name);
    setSlug(initial.slug);
    setDescription(initial.description);
    setVersion(initial.version || "1.0.0");
    setMarkdown(initial.content_markdown);
    setEnabled(initial.enabled);
    setError("");
    setSaving(false);
  }, [open, initial]);

  const scan = scanTeamSkillContent({
    slug: slug || "skill",
    content_markdown: markdown,
    files: [],
  });

  const handleSave = async () => {
    if (readOnly || saving) return;
    if (!name.trim()) {
      setError("Enter a skill name.");
      return;
    }
    if (!markdown.trim()) {
      setError("Enter the skill Markdown instructions.");
      return;
    }
    if (scan.blocked) {
      setError(
        scan.findings
          .filter((f) => f.severity === "critical")
          .map((f) => f.message)
          .join(" "),
      );
      return;
    }
    setSaving(true);
    setError("");
    try {
      await onSubmit(
        {
          slug: slug.trim() || undefined,
          name: name.trim(),
          description: description.trim(),
          version: version.trim() || "1.0.0",
          content_markdown: markdown.trim(),
          enabled,
        },
        initial?.id,
      );
      onOpenChange(false);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setSaving(false);
    }
  };

  const title = readOnly
    ? initial?.name || "Team skill"
    : initial?.id
      ? "Edit team skill"
      : "New team skill";

  return (
    <Dialog open={open} onOpenChange={(next) => !saving && onOpenChange(next)}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>
            {readOnly
              ? "Inspect this Team skill before applying it to your computer."
              : "Team skills sync Markdown instructions to Space members. Never include API keys or secrets."}
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          {readOnly ? (
            <div className="flex flex-col gap-3">
              {description ? (
                <Text size="meta" tone="muted" wrap>
                  {description}
                </Text>
              ) : null}
              <Text size="caption" tone="muted">
                Slug: {slug || "—"}, Version: {version || "1.0.0"}
              </Text>
              <CodeBlock header="SKILL.md" code={markdown} wrap />
            </div>
          ) : (
            <div className="flex flex-col gap-4">
              <Field label="Name">
                <Input
                  aria-label="Skill name"
                  placeholder="Release checklist"
                  maxLength={128}
                  disabled={saving}
                  value={name}
                  onChange={(event) => {
                    setName(event.target.value);
                    if (error) setError("");
                  }}
                />
              </Field>
              <Field
                label="Slug"
                hint="Lowercase letters, numbers, dashes, or underscores. Leave blank to generate from the name."
              >
                <Input
                  aria-label="Skill slug"
                  placeholder="release-checklist"
                  maxLength={64}
                  disabled={saving}
                  value={slug}
                  onChange={(event) => setSlug(event.target.value)}
                />
              </Field>
              <Field label="Version">
                <Input
                  aria-label="Skill version"
                  placeholder="1.0.0"
                  maxLength={64}
                  disabled={saving}
                  value={version}
                  onChange={(event) => setVersion(event.target.value)}
                />
              </Field>
              <Field label="Description">
                <Input
                  aria-label="Skill description"
                  placeholder="Guides agents through pre-release checks"
                  maxLength={1000}
                  disabled={saving}
                  value={description}
                  onChange={(event) => setDescription(event.target.value)}
                />
              </Field>
              <Field
                label="Markdown content (SKILL.md)"
                hint="YAML frontmatter is optional. Secret patterns and shell pipes are rejected."
              >
                <Textarea
                  aria-label="Markdown content"
                  className="w-full"
                  rows={10}
                  disabled={saving}
                  placeholder={
                    "---\nname: release-checklist\ndescription: Pre-release verification\n---\n\n1. Check changelog entries..."
                  }
                  value={markdown}
                  onChange={(event) => {
                    setMarkdown(event.target.value);
                    if (error) setError("");
                  }}
                />
              </Field>
              <div className="flex items-center justify-between gap-2">
                <Text size="control">Enabled for Space members</Text>
                <Switch
                  aria-label="Enabled for Space members"
                  checked={enabled}
                  disabled={saving}
                  onCheckedChange={(checked) => setEnabled(checked === true)}
                />
              </div>
              {scan.findings.length > 0 ? (
                <div className="flex flex-col gap-1">
                  {scan.findings.map((finding, index) => (
                    <Text
                      key={`${finding.code}-${index}`}
                      size="caption"
                      tone={finding.severity === "critical" ? "danger" : "muted"}
                      wrap
                    >
                      {finding.message}
                    </Text>
                  ))}
                </div>
              ) : null}
              {error ? <FieldError message={error} /> : null}
            </div>
          )}
        </DialogBody>
        <DialogFooter>
          {readOnly ? (
            <Button size="md" variant="primary" onClick={() => onOpenChange(false)}>
              Done
            </Button>
          ) : (
            <>
              <Button
                size="md"
                variant="quiet"
                disabled={saving}
                onClick={() => onOpenChange(false)}
              >
                Cancel
              </Button>
              <Button
                size="md"
                variant="primary"
                disabled={saving || scan.blocked}
                onClick={() => void handleSave()}
              >
                {initial?.id ? "Save" : "Create"}
              </Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function skillToDraft(skill: SpaceTeamSkill): TeamSkillDraft {
  return {
    id: skill.id,
    slug: skill.slug,
    name: skill.name,
    description: skill.description,
    version: skill.version,
    content_markdown: skill.content_markdown,
    enabled: skill.enabled,
  };
}
