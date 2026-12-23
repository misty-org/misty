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
  Text,
  notify,
} from "@misty/ui";
import { buildCompatibilityPrompt } from "@/features/extensions/adapter";
import {
  fetchAndScanGitHubRepo,
  type AddedExtensionRepo,
} from "@/features/extensions/github_repos";

const verdictBadge = {
  safe: <Badge tone="green">Safe</Badge>,
  warning: <Badge tone="amber">Review warnings</Badge>,
  blocked: <Badge tone="red">Blocked</Badge>,
};

const extensionCount = ({ extensions }: AddedExtensionRepo) =>
  `${extensions.length} extension${extensions.length === 1 ? "" : "s"}`;

export function ExtensionReposDialog({
  repos,
  onClose,
  onSaveRepo,
  onRemoveRepo,
}: {
  repos: readonly AddedExtensionRepo[];
  onClose: () => void;
  onSaveRepo: (repo: AddedExtensionRepo) => void;
  onRemoveRepo: (repoUrl: string) => void;
}) {
  const [urlInput, setUrlInput] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [preview, setPreview] = useState<AddedExtensionRepo | null>(null);

  const handleFetch = async (targetUrl: string) => {
    const trimmed = targetUrl.trim();
    if (!trimmed) return;
    setLoading(true);
    setError(null);
    setPreview(null);
    try {
      const scanned = await fetchAndScanGitHubRepo(trimmed);
      setPreview(scanned);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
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

  const canAddPreview = preview !== null && preview.security.verdict !== "blocked";

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="max-w-xl">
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
            <Text size="caption" tone="danger" role="alert">
              {error}
            </Text>
          ) : null}

          {loading ? <PaneLoading label="Scanning the repo" inline /> : null}

          {preview ? (
            <div className="flex flex-col gap-2">
              <RowGroup aria-label="Scan result">
                <SettingsRow
                  label={`${preview.owner}/${preview.repo}`}
                  description={[
                    extensionCount(preview),
                    preview.detectedFormats.join(", ") || "no standard manifest found",
                    `commit ${preview.commitSha.slice(0, 7)}`,
                  ].join(", ")}
                >
                  {verdictBadge[preview.security.verdict]}
                </SettingsRow>
                {preview.extensions.length === 0 ? (
                  <SettingsRow label="No Misty, Claude, MCP, or SKILL.md manifest detected.">
                    <Button
                      size="sm"
                      variant="quiet"
                      onClick={() => void handleCopyPrompt(preview.repoUrl)}
                    >
                      <Copy />
                      Copy AI prompt
                    </Button>
                  </SettingsRow>
                ) : null}
              </RowGroup>

              {preview.security.findings.length > 0 ? (
                <div className="max-h-40 overflow-y-auto">
                  <RowGroup aria-label="Scan findings">
                    {preview.security.findings.map((finding, idx) => (
                      <SettingsRow
                        key={`${finding.code}-${finding.path ?? idx}`}
                        label={finding.message}
                        description={finding.path}
                      >
                        {finding.severity === "critical" ? (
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
                    onClick={() => {
                      onSaveRepo(preview);
                      setPreview(null);
                      setUrlInput("");
                      notify({ message: `Added ${preview.owner}/${preview.repo}.` });
                    }}
                  >
                    {preview.security.verdict === "warning" ? "Add with warnings" : "Add repo"}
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
            <RowGroup aria-label="Added repos">
              {repos.map((repo) => (
                <SettingsRow
                  key={repo.repoUrl}
                  label={`${repo.owner}/${repo.repo}`}
                  description={`${extensionCount(repo)}, commit ${repo.commitSha.slice(0, 7)}`}
                >
                  <IconButton
                    label={`Rescan ${repo.owner}/${repo.repo}`}
                    disabled={loading}
                    onClick={() => void handleFetch(repo.repoUrl)}
                  >
                    <RefreshCw />
                  </IconButton>
                  <IconButton
                    label={`Remove ${repo.owner}/${repo.repo}`}
                    onClick={() => onRemoveRepo(repo.repoUrl)}
                  >
                    <Trash2 />
                  </IconButton>
                </SettingsRow>
              ))}
            </RowGroup>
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
