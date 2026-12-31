import { useCallback, useEffect, useMemo, useState } from "react";
import { RefreshCw } from "lucide-react";
import {
  Badge,
  ChoiceGroup,
  Disclosure,
  ErrorState,
  FieldError,
  Input,
  OptionSelect,
  PaneLoading,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  Stepper,
  Switch,
  Text,
  notify,
} from "@misty-ui/desktop";
import { errorText } from "@/shared/lib/format";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { ApprovalDecisionLog } from "./ApprovalDecisionLog";
import {
  folderBaseName,
  loadAutoPolicySnapshot,
  onAutoPolicyChanged,
  saveAutoJudgeConfig,
  savePersonalAutoPolicy,
  saveRepoAutoPolicy,
  type AutoJudgeConfig,
  type AutoPolicySnapshot,
  type ClaudeReviewer,
} from "./autoPolicyApi";
import { draftsEqual, fromDraft, toDraft, type DraftPolicyFields } from "./policyDraft";
import { PolicyEditorFields } from "./PolicyEditorFields";

type PolicyScopeTab = "personal" | "repo";

export function AutoPolicySection({
  activeRepoFolder,
  includeDecisionLog = true,
}: {
  /** Optional repository folder to open directly in the Repository rules tab. */
  activeRepoFolder?: string;
  /** Whether to render the Recent approval decisions log below the rules. Defaults to true. */
  includeDecisionLog?: boolean;
}) {
  const native = hasTauriInternals();
  const [selectedRepo, setSelectedRepo] = useState(activeRepoFolder ?? "");
  const [scopeTab, setScopeTab] = useState<PolicyScopeTab>(activeRepoFolder ? "repo" : "personal");
  const [snapshot, setSnapshot] = useState<AutoPolicySnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [problem, setProblem] = useState("");
  const [savingConfig, setSavingConfig] = useState(false);
  const [configError, setConfigError] = useState("");
  const [modelDraft, setModelDraft] = useState("");

  const [personalDraft, setPersonalDraft] = useState<DraftPolicyFields | null>(null);
  const [repoDraft, setRepoDraft] = useState<DraftPolicyFields | null>(null);
  const [savingPolicy, setSavingPolicy] = useState(false);
  const [policyError, setPolicyError] = useState("");

  const load = useCallback(
    async (folder?: string) => {
      if (!native) {
        setLoading(false);
        return;
      }
      setLoading(true);
      setProblem("");
      try {
        const next = await loadAutoPolicySnapshot(folder ?? (selectedRepo || undefined));
        setSnapshot(next);
        setModelDraft(next.config.judgeModel);
        setPersonalDraft(toDraft(next.personal));
        setRepoDraft(next.repo ? toDraft(next.repo.document) : null);
        if (!folder && !selectedRepo && next.repo?.folder) {
          setSelectedRepo(next.repo.folder);
        }
      } catch (reason) {
        setProblem(errorText(reason));
      } finally {
        setLoading(false);
      }
    },
    [native, selectedRepo],
  );

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => onAutoPolicyChanged(() => void load()), [load]);

  const updateConfig = async (patch: Partial<AutoJudgeConfig>) => {
    if (!snapshot || savingConfig) return;
    const nextConfig: AutoJudgeConfig = { ...snapshot.config, ...patch };
    setSavingConfig(true);
    setConfigError("");
    try {
      const saved = await saveAutoJudgeConfig(nextConfig);
      setSnapshot((prev) => (prev ? { ...prev, config: saved } : prev));
      setModelDraft(saved.judgeModel);
    } catch (reason) {
      const msg = errorText(reason);
      setConfigError(msg);
      notify({ tone: "error", message: msg });
    } finally {
      setSavingConfig(false);
    }
  };

  const handleRepoSelect = async (folder: string) => {
    setSelectedRepo(folder);
    setPolicyError("");
    await load(folder);
  };

  const personalDirty = useMemo(() => {
    if (!snapshot || !personalDraft) return false;
    return !draftsEqual(personalDraft, toDraft(snapshot.personal));
  }, [personalDraft, snapshot]);

  const repoDirty = useMemo(() => {
    if (!snapshot?.repo || !repoDraft) return false;
    return !draftsEqual(repoDraft, toDraft(snapshot.repo.document));
  }, [repoDraft, snapshot]);

  const savePersonal = async () => {
    if (!personalDraft || savingPolicy) return;
    setSavingPolicy(true);
    setPolicyError("");
    try {
      const saved = await savePersonalAutoPolicy(fromDraft(personalDraft));
      setSnapshot((prev) => (prev ? { ...prev, personal: saved } : prev));
      setPersonalDraft(toDraft(saved));
      notify({ message: "Personal approval rules saved." });
    } catch (reason) {
      const msg = errorText(reason);
      setPolicyError(msg);
      notify({ tone: "error", message: msg });
    } finally {
      setSavingPolicy(false);
    }
  };

  const saveRepo = async () => {
    if (!snapshot?.repo || !repoDraft || savingPolicy) return;
    setSavingPolicy(true);
    setPolicyError("");
    try {
      const saved = await saveRepoAutoPolicy(snapshot.repo.folder, fromDraft(repoDraft));
      setSnapshot((prev) => (prev ? { ...prev, repo: saved } : prev));
      setRepoDraft(toDraft(saved.document));
      notify({ message: "Repository policy saved to .misty/auto-policy.md." });
    } catch (reason) {
      const msg = errorText(reason);
      setPolicyError(msg);
      notify({ tone: "error", message: msg });
    } finally {
      setSavingPolicy(false);
    }
  };

  if (!native) {
    return (
      <Text size="meta" tone="muted">
        Auto mode judge and plain-word approval policies are configured on the desktop app.
      </Text>
    );
  }

  if (problem && !snapshot) {
    return (
      <ErrorState
        inline
        title="Auto approval settings couldn't load"
        line={problem}
        action={{ label: "Try again", icon: RefreshCw, onClick: () => void load() }}
      />
    );
  }

  if (loading && !snapshot) {
    return <PaneLoading label="Auto approval settings" inline />;
  }

  if (!snapshot || !personalDraft) return null;

  const providerOptions = [
    { value: "automatic", label: "Automatic (installed local CLI)" },
    ...snapshot.availableJudges.map((judge) => ({
      value: judge.id,
      label: judge.installed ? judge.label : `${judge.label} (not installed)`,
      disabled: !judge.installed,
    })),
  ];

  const claudeReviewerOptions = [
    { value: "misty_judge", label: "Misty judge (uses your rules)" },
    { value: "claude_classifier", label: "Claude built-in classifier" },
  ];

  const anyJudgeInstalled = snapshot.availableJudges.some((j) => j.installed);
  const timeoutSeconds = Math.round(snapshot.config.timeoutMs / 1000);
  const repoOptions = snapshot.linkedFolders.map((folder) => ({
    value: folder,
    label: folderBaseName(folder),
  }));

  return (
    <RowGroupStack>
      <SettingsSection
        title="Auto mode judge"
        description="In Auto (judge) mode, routine commands are reviewed against your guardrails and rules. When the judge is unavailable, times out, or is unsure, Misty fails closed and asks you."
      >
        <SettingsRow
          label="Enable Auto (judge) evaluation"
          description="Experimental. Turning this off routes every Auto (judge) action to you for approval."
        >
          <div className="flex items-center gap-2">
            <Badge variant="secondary">Experimental</Badge>
            <Switch
              aria-label="Enable Auto (judge) evaluation"
              checked={snapshot.config.enabled}
              disabled={savingConfig}
              onCheckedChange={(enabled) => void updateConfig({ enabled })}
            />
          </div>
        </SettingsRow>

        <SettingsRow
          label="Claude Code reviewer"
          description="Claude's built-in classifier runs faster via Claude's own auto mode, but your plain-word rules apply only when Misty's judge reviews."
          disabled={!snapshot.config.enabled}
        >
          <OptionSelect
            aria-label="Claude Code reviewer"
            value={snapshot.config.claudeReviewer}
            options={claudeReviewerOptions}
            disabled={savingConfig || !snapshot.config.enabled}
            onValueChange={(value) =>
              void updateConfig({ claudeReviewer: value as ClaudeReviewer })
            }
          />
        </SettingsRow>

        <SettingsRow
          label="Judge provider"
          description={
            anyJudgeInstalled
              ? "Local CLI invoked with no tools to return a strict JSON verdict."
              : "No judge CLI found on this machine. Auto (judge) mode will ask you instead."
          }
          disabled={!snapshot.config.enabled}
        >
          <OptionSelect
            aria-label="Judge provider"
            value={snapshot.config.judgeProvider}
            options={providerOptions}
            disabled={savingConfig || !snapshot.config.enabled}
            onValueChange={(judgeProvider) => void updateConfig({ judgeProvider })}
          />
        </SettingsRow>

        <SettingsRow
          label="Judge model"
          description="Optional model override for the chosen judge provider. Leave blank for its default."
          disabled={!snapshot.config.enabled}
        >
          <Input
            aria-label="Judge model"
            placeholder="Provider default"
            value={modelDraft}
            disabled={savingConfig || !snapshot.config.enabled}
            onChange={(event) => setModelDraft(event.target.value)}
            onBlur={() => {
              const trimmed = modelDraft.trim();
              if (trimmed !== snapshot.config.judgeModel) {
                void updateConfig({ judgeModel: trimmed });
              }
            }}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                const trimmed = modelDraft.trim();
                if (trimmed !== snapshot.config.judgeModel) {
                  void updateConfig({ judgeModel: trimmed });
                }
              }
              if (event.key === "Escape") {
                setModelDraft(snapshot.config.judgeModel);
              }
            }}
          />
        </SettingsRow>

        <SettingsRow
          label="Judge timeout"
          description="If the judge does not respond within this time, Misty stops waiting and asks you."
          disabled={!snapshot.config.enabled}
        >
          <Stepper
            label="Judge timeout"
            value={timeoutSeconds}
            min={2}
            max={60}
            step={2}
            formatValue={(seconds) => `${seconds} s`}
            disabled={savingConfig || !snapshot.config.enabled}
            onChange={(seconds) => void updateConfig({ timeoutMs: seconds * 1000 })}
          />
        </SettingsRow>

        {configError ? (
          <SettingsRow label="Judge configuration error">
            <FieldError message={configError} />
          </SettingsRow>
        ) : null}
      </SettingsSection>

      <SettingsSection
        title="Approval rules in plain words"
        description="Write rules in plain language. Repository rules in .misty/auto-policy.md layer with personal rules, and stricter rules always win."
      >
        <div className="flex flex-col gap-3 p-2">
          <ChoiceGroup
            label="Rule scope"
            value={scopeTab}
            options={[
              { value: "personal", label: "Personal rules" },
              { value: "repo", label: "Repository (.misty/auto-policy.md)" },
            ]}
            onChange={(value) => {
              setScopeTab(value as PolicyScopeTab);
              setPolicyError("");
            }}
          />

          {scopeTab === "personal" ? (
            <PolicyEditorFields
              draft={personalDraft}
              disabled={savingPolicy}
              isRepo={false}
              onChange={setPersonalDraft}
              dirty={personalDirty}
              onDiscard={() => {
                setPersonalDraft(toDraft(snapshot.personal));
                setPolicyError("");
              }}
              onSave={() => void savePersonal()}
              saveLabel="Save rules"
            />
          ) : repoOptions.length === 0 ? (
            <Text size="meta" tone="muted" wrap>
              Link a repository folder first to view or edit its .misty/auto-policy.md file.
            </Text>
          ) : (
            <div className="flex flex-col gap-3">
              <SettingsRow
                label="Repository"
                description={
                  snapshot.repo
                    ? snapshot.repo.exists
                      ? `Editing ${snapshot.repo.path}`
                      : `Saving creates ${snapshot.repo.path}`
                    : "Choose a linked repository."
                }
              >
                <OptionSelect
                  aria-label="Repository"
                  value={snapshot.repo?.folder ?? selectedRepo}
                  options={repoOptions}
                  disabled={savingPolicy}
                  onValueChange={(folder) => void handleRepoSelect(folder)}
                />
              </SettingsRow>

              <Text size="meta" tone="muted" wrap>
                Repository rules can only add restrictions. Ask first and Never allow entries merge
                with your personal rules; repository Always allow lines are ignored and cannot
                loosen personal Never allow rules or built-in guardrails.
              </Text>

              {snapshot.repo && snapshot.repo.ignoredAlwaysAllowCount > 0 ? (
                <Text size="caption" tone="muted" wrap>
                  {snapshot.repo.ignoredAlwaysAllowCount} Always allow{" "}
                  {snapshot.repo.ignoredAlwaysAllowCount === 1 ? "line" : "lines"} in this
                  repository file are ignored for safety.
                </Text>
              ) : null}

              {repoDraft ? (
                <PolicyEditorFields
                  draft={repoDraft}
                  disabled={savingPolicy}
                  isRepo
                  onChange={setRepoDraft}
                  dirty={repoDirty}
                  onDiscard={() => {
                    if (snapshot.repo) setRepoDraft(toDraft(snapshot.repo.document));
                    setPolicyError("");
                  }}
                  onSave={() => void saveRepo()}
                  saveLabel="Save"
                />
              ) : null}
            </div>
          )}

          {policyError ? <FieldError message={policyError} /> : null}
        </div>

        <Disclosure kind="row" title="Built-in guardrails (always enforced)">
          <div className="flex flex-col gap-2 px-2">
            <Text size="meta" tone="muted" wrap>
              Hardcoded guardrails run before your rules and the judge, and can never be overridden.
            </Text>
            {snapshot.builtinGuardrails.map((item) => (
              <div key={item.id} className="flex flex-col gap-0.5">
                <Text size="control">{item.title}</Text>
                <Text size="caption" tone="muted" wrap>
                  {item.description}
                </Text>
              </div>
            ))}
          </div>
        </Disclosure>
      </SettingsSection>

      {includeDecisionLog ? <ApprovalDecisionLog onRuleAdded={() => void load()} /> : null}
    </RowGroupStack>
  );
}

export default AutoPolicySection;
