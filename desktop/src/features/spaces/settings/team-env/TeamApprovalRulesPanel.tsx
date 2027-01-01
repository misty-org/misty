import { useEffect, useMemo, useState } from "react";
import { History } from "lucide-react";
import {
  Badge,
  Button,
  FieldError,
  Input,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { APIRequestError } from "@api/client/errors";
import { linesToRules, rulesToLines } from "@features/spaces/permissions/autoPolicyApi";
import { errorText } from "@shared/lib/format";
import { PermissionHistoryDrawer } from "@features/spaces/team-environment";
import {
  useTeamEnvStore,
  type SpaceTeamApprovalPolicy,
  type TeamPlainPolicy,
} from "@features/spaces/team-environment";

interface DraftFields {
  environment: string;
  askFirst: string;
  neverAllow: string;
  notes: string;
  summary: string;
}

function toDraft(policy: TeamPlainPolicy): DraftFields {
  return {
    environment: policy.environment,
    askFirst: rulesToLines(policy.ask_first),
    neverAllow: rulesToLines(policy.never_allow),
    notes: policy.notes,
    summary: "",
  };
}

function fromDraft(draft: DraftFields): TeamPlainPolicy {
  return {
    environment: draft.environment.trim(),
    ask_first: linesToRules(draft.askFirst),
    never_allow: linesToRules(draft.neverAllow),
    notes: draft.notes.trim(),
  };
}

const dateFormatter = new Intl.DateTimeFormat(undefined, {
  dateStyle: "medium",
  timeStyle: "short",
});

export function TeamApprovalRulesPanel({
  spaceId,
  spaceName,
  policy,
  onReload,
}: {
  spaceId: string;
  spaceName: string;
  policy: SpaceTeamApprovalPolicy;
  onReload: () => Promise<void>;
}) {
  const [draft, setDraft] = useState<DraftFields>(() => toDraft(policy.plain_policy));
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [conflict, setConflict] = useState(false);
  const [historyOpen, setHistoryOpen] = useState(false);

  const serverDraft = useMemo(() => toDraft(policy.plain_policy), [policy.plain_policy]);

  useEffect(() => {
    setDraft(toDraft(policy.plain_policy));
    setConflict(false);
    setError("");
  }, [policy.revision, policy.plain_policy]);

  const dirty =
    draft.environment !== serverDraft.environment ||
    draft.askFirst !== serverDraft.askFirst ||
    draft.neverAllow !== serverDraft.neverAllow ||
    draft.notes !== serverDraft.notes;

  const updatedLabel = policy.updated_at
    ? `Rev #${policy.revision}, saved by ${policy.updated_by_name || "Space admin"} on ${dateFormatter.format(new Date(policy.updated_at))}`
    : "Using Misty defaults (no Space policy saved yet)";

  const save = async () => {
    if (!policy.can_edit || saving || !dirty) return;
    setSaving(true);
    setError("");
    setConflict(false);
    try {
      await useTeamEnvStore.getState().saveApprovalPolicy(spaceId, {
        revision: policy.revision,
        plain_policy: fromDraft(draft),
        summary: draft.summary.trim() || undefined,
      });
      notify({ message: "Space approval policy saved." });
    } catch (reason) {
      if (reason instanceof APIRequestError && reason.status === 409) {
        setConflict(true);
        setError("Another admin updated this policy. Reload to view the latest revision.");
      } else {
        const msg = errorText(reason);
        setError(msg);
        notify({ tone: "error", message: msg });
      }
    } finally {
      setSaving(false);
    }
  };

  const patch = (key: keyof DraftFields, value: string) => {
    setDraft((prev) => ({ ...prev, [key]: value }));
    if (error) setError("");
  };

  return (
    <RowGroupStack>
      <SettingsSection
        title="Space approval policy"
        description={`Plain-word rules shared with everyone in ${spaceName}. They combine with each member's personal Auto rules and built-in guardrails, and the stricter rule always wins.`}
      >
        <SettingsRow label="Policy revision" description={updatedLabel}>
          <div className="flex items-center gap-2">
            {policy.revision > 0 ? (
              <Badge variant="secondary">Rev #{policy.revision}</Badge>
            ) : (
              <Badge variant="secondary">Default</Badge>
            )}
            <Button size="md" variant="secondary" onClick={() => setHistoryOpen(true)}>
              <History aria-hidden="true" />
              Version history
            </Button>
          </div>
        </SettingsRow>

        <SettingsRow
          label="Stricter rule wins"
          description="Space policies can add Ask first and Never allow boundaries plus Environment context and Notes. They can never loosen a member's personal Never allow rules or Misty's hardcoded safety guardrails."
        >
          <Badge tone="blue">Enforced</Badge>
        </SettingsRow>

        {!policy.can_edit ? (
          <SettingsRow
            label="Access"
            description="Only Space admins with agent rules permission can edit this policy. You can still inspect every saved revision in version history."
          >
            <Badge variant="secondary">Read only</Badge>
          </SettingsRow>
        ) : null}

        {conflict ? (
          <SettingsRow
            label="Revision conflict"
            description="Someone else saved a newer revision while you were editing."
          >
            <Button size="md" variant="secondary" onClick={() => void onReload()}>
              Load latest
            </Button>
          </SettingsRow>
        ) : null}

        <SettingsRow
          stacked
          label="Ask first"
          description="One rule per line. Actions that always pause for the member's approval."
        >
          <Textarea
            aria-label="Ask first"
            className="w-full"
            rows={4}
            readOnly={!policy.can_edit}
            disabled={saving}
            placeholder="Such as: Run database schema migrations or modify CI workflows"
            value={draft.askFirst}
            onChange={(event) => patch("askFirst", event.target.value)}
          />
        </SettingsRow>

        <SettingsRow
          stacked
          label="Never allow"
          description="One rule per line. Boundaries that are denied immediately and never auto-approved."
        >
          <Textarea
            aria-label="Never allow"
            className="w-full"
            rows={4}
            readOnly={!policy.can_edit}
            disabled={saving}
            placeholder="Such as: Push directly to production branches or delete release tags"
            value={draft.neverAllow}
            onChange={(event) => patch("neverAllow", event.target.value)}
          />
        </SettingsRow>

        <SettingsRow
          stacked
          label="Environment"
          description="Non-secret context about shared repositories, staging hosts, or tooling. Never enter API keys or passwords."
        >
          <Textarea
            aria-label="Environment"
            className="w-full"
            rows={3}
            readOnly={!policy.can_edit}
            disabled={saving}
            placeholder="Such as: Primary monorepo uses Go + TypeScript with staging at staging.example.com."
            value={draft.environment}
            onChange={(event) => patch("environment", event.target.value)}
          />
        </SettingsRow>

        <SettingsRow
          stacked
          label="Notes"
          description="Plain-language guidance shown to the approval judge (advisory)."
        >
          <Textarea
            aria-label="Notes"
            className="w-full"
            rows={3}
            readOnly={!policy.can_edit}
            disabled={saving}
            placeholder="Such as: Prefer asking before adding new runtime dependencies."
            value={draft.notes}
            onChange={(event) => patch("notes", event.target.value)}
          />
        </SettingsRow>

        {policy.can_edit ? (
          <>
            <SettingsRow
              label="Change summary"
              description="Optional short note recorded in version history."
            >
              <Input
                aria-label="Change summary"
                placeholder="Such as: Require approval for Terraform applies"
                maxLength={280}
                disabled={saving}
                value={draft.summary}
                onChange={(event) => patch("summary", event.target.value)}
              />
            </SettingsRow>

            {error ? (
              <SettingsRow label="Save error">
                <FieldError message={error} />
              </SettingsRow>
            ) : null}

            <div className="flex items-center justify-end gap-2 px-2 py-2">
              <Button
                size="md"
                variant="secondary"
                disabled={saving || !dirty}
                onClick={() => {
                  setDraft(toDraft(policy.plain_policy));
                  setError("");
                  setConflict(false);
                }}
              >
                Discard
              </Button>
              <Button
                size="md"
                variant="primary"
                disabled={saving || !dirty || conflict}
                onClick={() => void save()}
              >
                Save
              </Button>
            </div>
          </>
        ) : (
          <div className="px-2 py-1">
            <Text size="caption" tone="muted" wrap>
              {policy.plain_policy.ask_first.length === 0 &&
              policy.plain_policy.never_allow.length === 0 &&
              !policy.plain_policy.environment &&
              !policy.plain_policy.notes
                ? "No custom Space approval rules have been added yet."
                : "These Space rules layer with your personal rules on this computer."}
            </Text>
          </div>
        )}
      </SettingsSection>

      <PermissionHistoryDrawer
        spaceId={spaceId}
        open={historyOpen}
        onOpenChange={setHistoryOpen}
        onRestored={() => void onReload()}
      />
    </RowGroupStack>
  );
}
