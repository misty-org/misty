import { useCallback, useEffect, useMemo, useState } from "react";
import { RefreshCw, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  CollectionFilterMenu,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Disclosure,
  ErrorState,
  Field,
  FieldError,
  IconButton,
  PaneLoading,
  SearchField,
  SettingsSection,
  Text,
  Textarea,
  notify,
  type CollectionFilterGroup,
} from "@misty-ui/desktop";
import { confirmAction } from "@/shared/lib/confirmAction";
import { errorText } from "@/shared/lib/format";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  appendPersonalAllowRule,
  clearApprovalDecisions,
  draftAllowRuleFromDecision,
  folderBaseName,
  listApprovalDecisions,
  onAutoPolicyChanged,
  type ApprovalDecisionEntry,
  type DecisionSource,
  type LoggedDecision,
} from "./autoPolicyApi";

type DecisionFilter = "all" | LoggedDecision;

const decisionBadge: Record<LoggedDecision, { label: string; tone: "green" | "amber" | "red" }> = {
  allow: { label: "Allowed", tone: "green" },
  ask: { label: "Asked you", tone: "amber" },
  deny: { label: "Denied", tone: "red" },
};

const sourceLabel: Record<DecisionSource, string> = {
  guardrail: "Guardrail",
  rule: "Rule",
  judge: "Judge",
  user: "You",
};

function formatDecisionTime(ms: number): string {
  if (!ms) return "";
  try {
    return new Date(ms).toLocaleString();
  } catch {
    return "";
  }
}

export function ApprovalDecisionLog({
  onRuleAdded,
  compact = false,
}: {
  /** Called after the user adds a plain-word Always allow rule from a logged entry. */
  onRuleAdded?: () => void;
  compact?: boolean;
}) {
  const native = hasTauriInternals();
  const [entries, setEntries] = useState<ApprovalDecisionEntry[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [problem, setProblem] = useState("");
  const [decisionFilter, setDecisionFilter] = useState<DecisionFilter>("all");
  const [query, setQuery] = useState("");
  const [clearing, setClearing] = useState(false);

  const [allowTarget, setAllowTarget] = useState<ApprovalDecisionEntry | null>(null);
  const [allowDraft, setAllowDraft] = useState("");
  const [allowSaving, setAllowSaving] = useState(false);
  const [allowError, setAllowError] = useState("");

  const load = useCallback(async () => {
    if (!native) return;
    setLoading(true);
    setProblem("");
    try {
      const rows = await listApprovalDecisions({
        decision: decisionFilter,
        query: query.trim() || undefined,
        limit: 200,
      });
      setEntries(rows);
    } catch (reason) {
      setProblem(errorText(reason));
    } finally {
      setLoading(false);
    }
  }, [decisionFilter, native, query]);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => onAutoPolicyChanged(() => void load()), [load]);

  const filterGroups = useMemo<CollectionFilterGroup[]>(
    () => [
      {
        label: "Decision",
        value: decisionFilter,
        defaultValue: "all",
        options: [
          { value: "all", label: "All decisions" },
          { value: "allow", label: "Allowed" },
          { value: "ask", label: "Asked you" },
          { value: "deny", label: "Denied" },
        ],
        onChange: (value) => setDecisionFilter(value as DecisionFilter),
      },
    ],
    [decisionFilter],
  );

  const handleClear = async () => {
    const confirmed = await confirmAction(
      "Clear all recorded approval decisions on this computer? Your rules stay unchanged.",
      "Clear",
    );
    if (!confirmed) return;
    setClearing(true);
    try {
      await clearApprovalDecisions();
      setEntries([]);
      notify({ message: "Approval decision log cleared." });
    } catch (reason) {
      notify({ tone: "error", message: errorText(reason) });
    } finally {
      setClearing(false);
    }
  };

  const openAllowDialog = (entry: ApprovalDecisionEntry) => {
    setAllowTarget(entry);
    setAllowDraft(draftAllowRuleFromDecision(entry));
    setAllowError("");
  };

  const confirmAllowRule = async () => {
    if (!allowDraft.trim()) {
      setAllowError("Enter a rule describing what to allow.");
      return;
    }
    setAllowSaving(true);
    setAllowError("");
    try {
      await appendPersonalAllowRule(allowDraft.trim());
      setAllowTarget(null);
      setAllowDraft("");
      notify({ message: "Added to your Always allow rules." });
      onRuleAdded?.();
    } catch (reason) {
      setAllowError(errorText(reason));
    } finally {
      setAllowSaving(false);
    }
  };

  if (!native) {
    return (
      <Text size="meta" tone="muted" wrap>
        Approval decisions are stored locally on the desktop app.
      </Text>
    );
  }

  return (
    <SettingsSection
      title={compact ? undefined : "Recent approval decisions"}
      description="The last 200 guardrail, rule, judge, and manual decisions on this computer. Secrets are redacted and decisions stay on this device."
    >
      <div className="flex flex-col gap-3 p-2">
        <div className="flex items-center gap-2">
          <SearchField
            wide
            aria-label="Search approval decisions"
            placeholder="Search tools, commands, folders, or reasons"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onClear={() => setQuery("")}
          />
          <CollectionFilterMenu
            label="Filter decisions"
            groups={filterGroups}
            active={decisionFilter !== "all"}
            onReset={() => setDecisionFilter("all")}
          />
          <IconButton label="Refresh decisions" disabled={loading} onClick={() => void load()}>
            <RefreshCw />
          </IconButton>
          <IconButton
            label="Clear decision log"
            disabled={clearing || !entries?.length}
            onClick={() => void handleClear()}
          >
            <Trash2 />
          </IconButton>
        </div>

        {problem ? (
          <ErrorState
            inline
            title="Decisions couldn't load"
            line={problem}
            action={{ label: "Try again", icon: RefreshCw, onClick: () => void load() }}
          />
        ) : entries === null ? (
          <PaneLoading label="Approval decisions" inline />
        ) : entries.length === 0 ? (
          <Text size="meta" tone="muted">
            {decisionFilter !== "all" || query.trim()
              ? "No recorded decisions match your filter."
              : "No approval decisions recorded yet."}
          </Text>
        ) : (
          <div className="flex flex-col gap-2" data-testid="approval-decision-log">
            {entries.map((entry) => {
              const badge = decisionBadge[entry.decision];
              const canAllowFromNowOn =
                (entry.decision === "ask" || entry.decision === "deny") &&
                !entry.hardcodedGuardrail;
              const repoName = entry.folder ? folderBaseName(entry.folder) : "";
              return (
                <div key={entry.id} className="flex flex-col gap-1.5 py-1.5">
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-1.5">
                      <Badge tone={badge.tone}>{badge.label}</Badge>
                      <Badge variant="outline">{sourceLabel[entry.source]}</Badge>
                      {entry.autoApproved ? <Badge tone="violet">Auto</Badge> : null}
                    </div>
                    <Text size="caption" tone="muted">
                      {formatDecisionTime(entry.createdAt)}
                    </Text>
                  </div>

                  <Text size="control" wrap>
                    {entry.summary}
                  </Text>

                  {repoName ? (
                    <Text size="caption" tone="muted">
                      {repoName}
                    </Text>
                  ) : null}

                  <Disclosure kind="row" title="Why">
                    <div className="flex flex-col gap-1.5 px-1.5">
                      <Text size="meta" tone="muted" wrap>
                        {entry.reason || "No explanation recorded."}
                      </Text>
                      {entry.ruleMatched ? (
                        <Text size="caption" tone="muted" wrap>
                          Matched rule: {entry.ruleMatched}
                        </Text>
                      ) : null}
                      {entry.engine ? (
                        <Text size="caption" tone="muted">
                          Engine: {entry.engine}
                        </Text>
                      ) : null}
                      {entry.conversationId ? (
                        <Text size="caption" tone="muted">
                          Conversation: {entry.conversationId}
                        </Text>
                      ) : null}
                    </div>
                  </Disclosure>

                  {canAllowFromNowOn ? (
                    <div className="flex items-center justify-end">
                      <Button size="sm" variant="secondary" onClick={() => openAllowDialog(entry)}>
                        Allow from now on…
                      </Button>
                    </div>
                  ) : null}
                </div>
              );
            })}
          </div>
        )}
      </div>

      <Dialog
        open={Boolean(allowTarget)}
        onOpenChange={(open) => {
          if (!open && !allowSaving) setAllowTarget(null);
        }}
      >
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>Allow from now on</DialogTitle>
          </DialogHeader>
          <DialogBody>
            <div className="flex flex-col gap-3">
              <Text size="meta" tone="muted" wrap>
                Edit this plain-language rule before adding it to your personal Always allow list.
                Built-in guardrails and Never allow rules still take precedence.
              </Text>
              <Field label="Always allow rule">
                <Textarea
                  aria-label="Always allow rule"
                  rows={3}
                  value={allowDraft}
                  disabled={allowSaving}
                  onChange={(event) => {
                    setAllowDraft(event.target.value);
                    if (allowError) setAllowError("");
                  }}
                />
              </Field>
              {allowError ? <FieldError message={allowError} /> : null}
            </div>
          </DialogBody>
          <DialogFooter>
            <Button variant="secondary" disabled={allowSaving} onClick={() => setAllowTarget(null)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              disabled={allowSaving || !allowDraft.trim()}
              onClick={() => void confirmAllowRule()}
            >
              Add rule
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </SettingsSection>
  );
}

export default ApprovalDecisionLog;
