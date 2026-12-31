import { useMemo, useState } from "react";
import { Play, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  Disclosure,
  FieldError,
  InlineLink,
  Input,
  OptionSelect,
  OverflowFadeText,
  RowGroup,
  RowItem,
  Switch,
  Text,
  notify,
} from "@misty-ui/desktop";
import {
  DesktopSettingsRow as Row,
  DesktopSettingsSection as Section,
  useWorktreeDefaults,
} from "@/features/settings";
import { worktreePrefix } from "@misty/work/workspaces/worktreeNames";
import { parseRemoteFolder } from "@misty/work/project/remoteFolder";
import { useRepositoryRegistry, type LocalRepositoryEntry } from "./repositoryRegistry";
import { runAutoCleanupPass } from "./worktreeAutoCleanupHelpers";
import type { RepoWorktreeGroup } from "./worktreeInventory";
import {
  clearWorktreeCleanupHistory,
  normalizeRepoKey,
  setRepoWorktreePrefix,
  updateWorktreeAutoCleanupSettings,
  useRepoWorktreePrefixes,
  useWorktreeAutoCleanupSettings,
  useWorktreeCleanupHistory,
} from "./worktreePrefs";
import { failureText } from "./worktrees";

const PRESET_DAYS = ["7", "14", "30", "60", "90"] as const;

function formatTimestamp(ms?: number): string {
  if (!ms) return "Never";
  try {
    return new Intl.DateTimeFormat(undefined, {
      month: "short",
      day: "numeric",
      hour: "numeric",
      minute: "2-digit",
    }).format(new Date(ms));
  } catch {
    return "Recently";
  }
}

function RepoPrefixRow({
  scope,
  repo,
  override,
  mistyPrefix,
  personalPrefix,
}: {
  scope: string;
  repo: LocalRepositoryEntry;
  override: string | undefined;
  mistyPrefix: string | null | undefined;
  personalPrefix: string;
}) {
  const [draft, setDraft] = useState<string>();
  const shown = draft ?? override ?? "";
  const validated = worktreePrefix(shown);
  const inheritedLabel = mistyPrefix
    ? `Default from misty.json (${mistyPrefix}/)`
    : personalPrefix
      ? `Personal default (${personalPrefix}/)`
      : "No prefix";

  const commit = () => {
    if (draft === undefined) return;
    if (validated === null) return;
    if (!draft.trim() && override === undefined) {
      setDraft(undefined);
      return;
    }
    setRepoWorktreePrefix(scope, repo.path, validated);
    setDraft(undefined);
  };

  return (
    <Row
      label={repo.name}
      description={
        override !== undefined ? (
          <>
            {override ? `Repository prefix (${override}/)` : "No prefix for this repository"}{" "}
            <InlineLink
              onClick={() => {
                setRepoWorktreePrefix(scope, repo.path, undefined);
                setDraft(undefined);
              }}
            >
              Reset
            </InlineLink>
          </>
        ) : (
          inheritedLabel
        )
      }
    >
      <div className="grid w-48 gap-1">
        <Input
          aria-label={`Branch prefix for ${repo.name}`}
          aria-invalid={validated === null}
          value={shown}
          placeholder={mistyPrefix || personalPrefix || "No prefix"}
          maxLength={100}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.nativeEvent.isComposing) return;
            if (event.key === "Enter") {
              event.preventDefault();
              event.currentTarget.blur();
            } else if (event.key === "Escape") {
              event.preventDefault();
              setDraft(undefined);
            }
          }}
          onBlur={commit}
        />
        {validated === null ? (
          <FieldError message="Use a valid Git prefix of up to 99 characters." />
        ) : null}
      </div>
    </Row>
  );
}

export function WorktreeAutoCleanupSection({
  account,
  scope,
  groups,
  onCleaned,
}: {
  account: string;
  scope: string;
  groups: readonly RepoWorktreeGroup[];
  onCleaned(): void;
}) {
  const { branchPrefix: personalPrefix } = useWorktreeDefaults();
  const rawRepos = useRepositoryRegistry(scope);
  const localGitRepos = useMemo(
    () => rawRepos.filter((r) => !r.hidden && r.isGit && !parseRemoteFolder(r.path)),
    [rawRepos],
  );
  const repoPrefixes = useRepoWorktreePrefixes(scope);
  const autoSettings = useWorktreeAutoCleanupSettings(scope);
  const history = useWorktreeCleanupHistory(scope);

  const [customDaysDraft, setCustomDaysDraft] = useState<string>();
  const [runningCleanup, setRunningCleanup] = useState(false);

  const policyByRepo = useMemo(() => {
    const map = new Map<string, RepoWorktreeGroup["cleanupPolicy"]>();
    for (const group of groups) {
      map.set(normalizeRepoKey(group.repo.path), group.cleanupPolicy);
    }
    return map;
  }, [groups]);

  const reposWithPolicy = useMemo(
    () =>
      groups.filter(
        (g) =>
          g.cleanupPolicy &&
          (g.cleanupPolicy.autoPruneMerged ||
            g.cleanupPolicy.maxWorktreeAgeDays !== null ||
            g.cleanupPolicy.cleanupRules.length > 0),
      ),
    [groups],
  );

  const presetValue = (PRESET_DAYS as readonly string[]).includes(String(autoSettings.inactiveDays))
    ? String(autoSettings.inactiveDays)
    : "custom";

  const commitCustomDays = () => {
    if (customDaysDraft === undefined) return;
    const parsed = Number.parseInt(customDaysDraft.trim(), 10);
    if (Number.isFinite(parsed) && parsed >= 1 && parsed <= 365) {
      updateWorktreeAutoCleanupSettings(scope, { inactiveDays: parsed });
    }
    setCustomDaysDraft(undefined);
  };

  const runCleanupNow = async () => {
    if (runningCleanup || !account) return;
    setRunningCleanup(true);
    try {
      const record = await runAutoCleanupPass({
        account,
        scope,
        trigger: "manual",
        forceRun: true,
      });
      if (!record || record.items.length === 0) {
        notify({
          tone: "neutral",
          message: `No inactive landed worktrees older than ${autoSettings.inactiveDays} days were found.`,
        });
      } else {
        notify({
          tone: record.failedCount > 0 ? "error" : "neutral",
          message: `Cleanup finished: ${record.removedCount} removed, ${record.skippedCount} skipped, ${record.failedCount} failed.`,
        });
      }
      onCleaned();
    } catch (cause) {
      notify({ tone: "error", message: failureText(cause) });
    } finally {
      setRunningCleanup(false);
    }
  };

  return (
    <>
      {localGitRepos.length > 0 ? (
        <Section
          title="Repository prefixes"
          description="Override the personal branch prefix for individual repositories. Takes precedence over your personal setting and misty.json."
        >
          {localGitRepos.map((repo) => {
            const key = normalizeRepoKey(repo.path);
            const override = Object.hasOwn(repoPrefixes, key) ? repoPrefixes[key] : undefined;
            const mistyPrefix = policyByRepo.get(key)?.branchPrefix;
            return (
              <RepoPrefixRow
                key={repo.id}
                scope={scope}
                repo={repo}
                override={override}
                mistyPrefix={mistyPrefix}
                personalPrefix={personalPrefix}
              />
            );
          })}
        </Section>
      ) : null}

      <Section
        title="Automatic cleanup"
        description="Optionally remove inactive worktrees that are clean and proven landed. Never touches dirty, unpushed, or active worktrees."
      >
        <Row
          label="Remove inactive landed worktrees"
          description={`Checked on startup and daily. Last checked: ${formatTimestamp(autoSettings.lastCheckedAt)}.`}
        >
          <Switch
            aria-label="Remove inactive landed worktrees"
            checked={autoSettings.enabled}
            onCheckedChange={(checked) =>
              updateWorktreeAutoCleanupSettings(scope, { enabled: checked })
            }
          />
        </Row>
        <Row
          label="Inactive after"
          description="Worktrees must be idle for at least this many days and merged into the default branch."
        >
          <div className="flex items-center gap-2">
            <OptionSelect
              aria-label="Inactive threshold preset"
              value={presetValue}
              options={[
                { value: "7", label: "7 days" },
                { value: "14", label: "14 days" },
                { value: "30", label: "30 days" },
                { value: "60", label: "60 days" },
                { value: "90", label: "90 days" },
                { value: "custom", label: "Custom" },
              ]}
              onValueChange={(next) => {
                if (next === "custom") {
                  setCustomDaysDraft(String(autoSettings.inactiveDays));
                } else {
                  setCustomDaysDraft(undefined);
                  updateWorktreeAutoCleanupSettings(scope, {
                    inactiveDays: Number.parseInt(next, 10),
                  });
                }
              }}
            />
            {presetValue === "custom" || customDaysDraft !== undefined ? (
              <Input
                aria-label="Custom inactive days"
                value={customDaysDraft ?? String(autoSettings.inactiveDays)}
                inputMode="numeric"
                maxLength={3}
                className="w-20"
                onChange={(event) => setCustomDaysDraft(event.target.value.replace(/[^0-9]/g, ""))}
                onKeyDown={(event) => {
                  if (event.key === "Enter") {
                    event.preventDefault();
                    commitCustomDays();
                  }
                }}
                onBlur={commitCustomDays}
              />
            ) : null}
          </div>
        </Row>
        {reposWithPolicy.length > 0 ? (
          <Row
            label="Repository misty.json policies"
            description={reposWithPolicy
              .map((g) => {
                const p = g.cleanupPolicy!;
                const parts: string[] = [];
                if (p.maxWorktreeAgeDays !== null) parts.push(`${p.maxWorktreeAgeDays}d max age`);
                if (p.autoPruneMerged) parts.push("auto-prune merged");
                if (p.cleanupRules.length > 0) parts.push(`${p.cleanupRules.length} rules`);
                return `${g.repo.name} (${parts.join(", ")})`;
              })
              .join("; ")}
          >
            <Badge tone="blue">{reposWithPolicy.length}</Badge>
          </Row>
        ) : null}
        <Row
          label="Run cleanup now"
          description="Check all repositories immediately and remove eligible inactive landed worktrees."
        >
          <Button
            variant="secondary"
            icon={Play}
            disabled={runningCleanup}
            onClick={() => void runCleanupNow()}
          >
            Run cleanup now
          </Button>
        </Row>
      </Section>

      <Section
        title="Cleanup history"
        description="Automatic and manual cleanup runs recorded on this computer (retained for 90 days)."
        action={
          history.length > 0
            ? {
                label: "Clear history",
                icon: Trash2,
                onSelect: () => clearWorktreeCleanupHistory(scope),
              }
            : undefined
        }
      >
        {history.length === 0 ? (
          <Row label="No cleanup runs yet" description="Completed runs will appear here.">
            {null}
          </Row>
        ) : (
          <div className="flex flex-col gap-2 py-1">
            {history.slice(0, 25).map((run) => (
              <Disclosure
                key={run.id}
                kind="row"
                title={
                  <div className="flex min-w-0 flex-1 items-center justify-between gap-2">
                    <Text as="span" size="meta" className="min-w-0">
                      <OverflowFadeText>
                        {formatTimestamp(run.finishedAt)}, {run.removedCount} removed,{" "}
                        {run.skippedCount} skipped, {run.failedCount} failed
                      </OverflowFadeText>
                    </Text>
                    <Badge variant="outline">
                      {run.trigger === "manual" ? "Manual" : "Auto"}, {run.thresholdDays}d
                    </Badge>
                  </div>
                }
              >
                {run.items.length === 0 ? (
                  <Text size="caption" tone="muted" className="px-2 py-1">
                    No worktrees qualified during this pass.
                  </Text>
                ) : (
                  <RowGroup className="mt-1">
                    {run.items.map((item, idx) => (
                      <RowItem key={`${run.id}-${idx}`} multiline>
                        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                          <div className="flex items-center justify-between gap-2">
                            <Text as="span" size="caption" className="min-w-0">
                              <OverflowFadeText>
                                {item.repoName} / {item.branch ?? item.worktreePath}
                              </OverflowFadeText>
                            </Text>
                            <Badge
                              tone={
                                item.outcome === "removed"
                                  ? "green"
                                  : item.outcome === "skipped"
                                    ? "amber"
                                    : "red"
                              }
                            >
                              {item.outcome === "removed"
                                ? "Removed"
                                : item.outcome === "skipped"
                                  ? "Skipped"
                                  : "Failed"}
                            </Badge>
                          </div>
                          {item.reason || item.settleWarning ? (
                            <Text size="micro" tone="muted" wrap>
                              {item.reason ?? item.settleWarning}
                            </Text>
                          ) : null}
                        </div>
                      </RowItem>
                    ))}
                  </RowGroup>
                )}
              </Disclosure>
            ))}
          </div>
        )}
      </Section>
    </>
  );
}
