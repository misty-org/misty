import { useState } from "react";
import { Copy, RefreshCw, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  IconButton,
  Input,
  PaneLoading,
  RowGroup,
  SettingsRow,
  Switch,
  Text,
  notify,
} from "@misty-ui/desktop";
import { extensionCount } from "@misty/agent-kit/extensions/extensionItems";
import type { ScannedExtensionRepo } from "@misty/agent-kit/extensions/extensionRequests";
import { buildCompatibilityPrompt } from "@misty/agent-kit/extensions/compatibilityPrompt";
import {
  fetchAndScanGitHubRepo,
  loadExtensionHubState,
} from "@features/settings/extensions/githubRepos";
import { errorText } from "@shared/lib/format";
import type { ExtensionHub } from "./extensionItems";
import {
  queuePendingSkillChange,
  readFollowedSkillRepos,
  setFollowedSkillRepo,
} from "./skillStore";

const verdictBadge = {
  safe: <Badge tone="green">Safe</Badge>,
  warning: <Badge tone="amber">Review warnings</Badge>,
  blocked: <Badge tone="red">Blocked</Badge>,
};

const shortCommit = (commit: string) => `commit ${commit.slice(0, 7)}`;

function formatRepoSkillsSnapshot(
  extensions:
    | readonly { kind: string; name: string; path?: string; content?: string }[]
    | undefined,
  fallbackMeta: string,
): string {
  const skills = (extensions ?? [])
    .filter((ext) => ext.kind === "skill" && ext.content)
    .sort((a, b) => (a.path || a.name).localeCompare(b.path || b.name));
  if (skills.length === 0) return fallbackMeta;
  return skills
    .map((skill) => `# === ${skill.path || skill.name} ===\n${skill.content!.trim()}`)
    .join("\n\n");
}

export function ExtensionReposDialog({
  hub,
  onClose,
}: {
  hub: Pick<ExtensionHub, "repos" | "scanRepo" | "addRepo" | "removeRepo">;
  onClose: () => void;
}) {
  const { repos } = hub;
  const [urlInput, setUrlInput] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [preview, setPreview] = useState<ScannedExtensionRepo | null>(null);
  const [followedMap, setFollowedMap] = useState(() => readFollowedSkillRepos());
  const [checkingFollowed, setCheckingFollowed] = useState(false);

  const toggleFollow = (repoUrl: string, commit: string, next: boolean) => {
    setFollowedSkillRepo(repoUrl, next, commit);
    setFollowedMap(readFollowedSkillRepos());
    notify({
      message: next
        ? "Following repository updates. New commits will queue for approval."
        : "Stopped following repository updates.",
    });
  };

  const checkFollowedRepos = async () => {
    const targets = repos.filter((r) => followedMap[r.url]?.followed);
    if (targets.length === 0) {
      notify({ message: "Turn on Follow for at least one repository first." });
      return;
    }
    setCheckingFollowed(true);
    let queued = 0;
    try {
      const hubState = await loadExtensionHubState().catch(() => null);
      for (const repo of targets) {
        const scanned = await hub.scanRepo(repo.url);
        const prevCommit = followedMap[repo.url]?.lastCommit ?? repo.commit;
        if (scanned.commit && scanned.commit !== prevCommit && scanned.verdict !== "blocked") {
          const currentStored = hubState?.repos.find((r) => r.repoUrl === repo.url);
          const fetchedFull = await fetchAndScanGitHubRepo(repo.url).catch(() => null);
          const beforeFallback = `repo: ${repo.url}\ncommit: ${prevCommit}\nextensions: ${repo.extensions}`;
          const afterFallback = `repo: ${repo.url}\ncommit: ${scanned.commit}\nextensions: ${scanned.extensions}\nformats: ${scanned.formats.join(", ")}`;
          const beforeContent = formatRepoSkillsSnapshot(currentStored?.extensions, beforeFallback);
          const afterContent = formatRepoSkillsSnapshot(fetchedFull?.extensions, afterFallback);
          queuePendingSkillChange({
            skillId: `repo-update:${repo.url}`,
            skillName: scanned.name || repo.name,
            source: "repo",
            authorLabel: repo.name,
            repoUrl: repo.url,
            targetCommit: scanned.commit,
            summary: `Repository updated from ${prevCommit.slice(0, 7)} to ${scanned.commit.slice(0, 7)} (${extensionCount(scanned.extensions)})`,
            beforeContent,
            afterContent,
          });
          queued += 1;
        }
      }
      setFollowedMap(readFollowedSkillRepos());
      notify({
        message:
          queued > 0
            ? `Queued ${queued} repository update${queued === 1 ? "" : "s"} in Pending changes for approval.`
            : "All followed skill repositories are already up to date.",
      });
    } catch (cause) {
      setError(errorText(cause));
    } finally {
      setCheckingFollowed(false);
    }
  };

  const handleFetch = async (targetUrl: string) => {
    const trimmed = targetUrl.trim();
    if (!trimmed) return;
    setLoading(true);
    setError(null);
    setPreview(null);
    try {
      setPreview(await hub.scanRepo(trimmed));
    } catch (cause) {
      setError(errorText(cause));
    } finally {
      setLoading(false);
    }
  };

  const handleAdd = async (repo: ScannedExtensionRepo) => {
    setLoading(true);
    setError(null);
    try {
      await hub.addRepo(repo);
      setPreview(null);
      setUrlInput("");
      notify({ message: `Added ${repo.name}.` });
    } catch (cause) {
      setError(errorText(cause));
    } finally {
      setLoading(false);
    }
  };

  const handleCopyPrompt = async (repoUrl: string) => {
    try {
      await navigator.clipboard.writeText(buildCompatibilityPrompt(repoUrl));
      notify({ message: "Copied AI compatibility prompt." });
    } catch {
      notify({ message: "Could not copy prompt.", tone: "error" });
    }
  };

  const canAddPreview = preview !== null && preview.verdict !== "blocked";

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="lg" className="max-w-xl">
        <DialogHeader>
          <DialogTitle>Extension repos</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <form
            className="flex items-center gap-2"
            onSubmit={(event) => {
              event.preventDefault();
              void handleFetch(urlInput);
            }}
          >
            <Input
              value={urlInput}
              onChange={(event) => setUrlInput(event.target.value)}
              placeholder="github.com/owner/repo"
              aria-label="GitHub repository URL"
              className="flex-1"
            />
            <Button type="submit" variant="secondary" disabled={loading || !urlInput.trim()}>
              Scan repo
            </Button>
          </form>

          {error ? (
            <Text size="caption" tone="danger" role="alert" wrap>
              {error}
            </Text>
          ) : null}

          {loading ? <PaneLoading label="Scanning the repo" inline /> : null}

          {preview ? (
            <div className="flex flex-col gap-2">
              <RowGroup aria-label="Scan result">
                <SettingsRow
                  label={preview.name}
                  description={[
                    extensionCount(preview.extensions),
                    preview.formats.join(", ") || "no standard manifest found",
                    shortCommit(preview.commit),
                  ].join(", ")}
                >
                  {verdictBadge[preview.verdict]}
                </SettingsRow>
                {preview.extensions === 0 ? (
                  <SettingsRow label="No Misty, Claude, MCP, or SKILL.md manifest detected.">
                    <Button
                      size="sm"
                      variant="quiet"
                      onClick={() => void handleCopyPrompt(preview.url)}
                    >
                      <Copy />
                      Copy AI prompt
                    </Button>
                  </SettingsRow>
                ) : null}
              </RowGroup>

              {preview.findings.length > 0 ? (
                <div className="max-h-40 overflow-y-auto">
                  <RowGroup aria-label="Scan findings">
                    {preview.findings.map((finding, idx) => (
                      <SettingsRow
                        key={`${finding.message}-${finding.path ?? ""}-${idx}`}
                        label={finding.message}
                        description={finding.path}
                      >
                        {finding.critical ? (
                          <Badge tone="red">Blocked</Badge>
                        ) : (
                          <Badge tone="amber">Warning</Badge>
                        )}
                      </SettingsRow>
                    ))}
                  </RowGroup>
                </div>
              ) : null}

              {canAddPreview ? (
                <div className="flex justify-end">
                  <Button
                    size="sm"
                    variant="primary"
                    disabled={loading}
                    onClick={() => void handleAdd(preview)}
                  >
                    {preview.verdict === "warning" ? "Add with warnings" : "Add repo"}
                  </Button>
                </div>
              ) : null}
            </div>
          ) : null}

          {repos.length === 0 ? (
            <Text size="caption" tone="muted" wrap>
              No GitHub extension repos added yet. Paste a public repo URL above to scan and pull
              its MCP servers and skills.
            </Text>
          ) : (
            <div className="flex flex-col gap-2">
              <div className="flex items-center justify-between gap-2">
                <Text size="caption" tone="muted" wrap>
                  Turn on Follow to track new commits and review updates before applying.
                </Text>
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={checkingFollowed || loading}
                  onClick={() => void checkFollowedRepos()}
                >
                  Check followed
                </Button>
              </div>
              <RowGroup aria-label="Added repos">
                {repos.map((repo) => {
                  const isFollowed = Boolean(followedMap[repo.url]?.followed);
                  return (
                    <SettingsRow
                      key={repo.url}
                      label={repo.name}
                      description={`${extensionCount(repo.extensions)}, ${shortCommit(repo.commit)}${isFollowed ? ", following updates" : ""}`}
                    >
                      <div className="flex items-center gap-1.5">
                        <Text size="caption" tone="muted">
                          Follow
                        </Text>
                        <Switch
                          aria-label={`Follow updates for ${repo.name}`}
                          checked={isFollowed}
                          onCheckedChange={(next) => toggleFollow(repo.url, repo.commit, next)}
                        />
                        <IconButton
                          label={`Rescan ${repo.name}`}
                          disabled={loading}
                          onClick={() => void handleFetch(repo.url)}
                        >
                          <RefreshCw />
                        </IconButton>
                        <IconButton
                          label={`Remove ${repo.name}`}
                          onClick={() => hub.removeRepo(repo.url)}
                        >
                          <Trash2 />
                        </IconButton>
                      </div>
                    </SettingsRow>
                  );
                })}
              </RowGroup>
            </div>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Close
          </Button>
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
