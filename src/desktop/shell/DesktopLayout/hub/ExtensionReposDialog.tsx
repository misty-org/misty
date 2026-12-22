import { useState } from "react";
import { Copy, GitBranch, RefreshCw, ShieldAlert, ShieldCheck, ShieldX, Trash2 } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  IconButton,
  Input,
  Text,
  notify,
} from "@misty/ui";
import { buildCompatibilityPrompt } from "@/features/extensions/adapter";
import {
  fetchAndScanGitHubRepo,
  type AddedExtensionRepo,
} from "@/features/extensions/github_repos";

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
              {loading ? "Scanning…" : "Scan repo"}
            </Button>
          </form>

          {error ? (
            <Text size="caption" tone="danger" role="alert">
              {error}
            </Text>
          ) : null}

          {preview ? (
            <div className="flex flex-col gap-2.5 rounded-md border border-charcoal-border bg-charcoal-bg p-3">
              <div className="flex items-center justify-between gap-2">
                <div className="min-w-0">
                  <div className="flex items-center gap-1.5 text-sm font-medium text-cream">
                    {preview.security.verdict === "safe" ? (
                      <ShieldCheck className="size-4 text-tone-green" />
                    ) : preview.security.verdict === "warning" ? (
                      <ShieldAlert className="size-4 text-tone-amber" />
                    ) : (
                      <ShieldX className="size-4 text-tone-red" />
                    )}
                    <span>
                      {preview.owner}/{preview.repo}
                    </span>
                  </div>
                  <Text size="caption" tone="muted">
                    {preview.extensions.length} extension
                    {preview.extensions.length === 1 ? "" : "s"} ·{" "}
                    {preview.detectedFormats.length > 0
                      ? preview.detectedFormats.join(", ")
                      : "no standard manifest found"}{" "}
                    · commit {preview.commitSha.slice(0, 7)}
                  </Text>
                </div>
                <Text
                  size="caption"
                  tone={
                    preview.security.verdict === "safe"
                      ? "default"
                      : preview.security.verdict === "warning"
                        ? "default"
                        : "danger"
                  }
                >
                  {preview.security.verdict === "safe"
                    ? "Safe"
                    : preview.security.verdict === "warning"
                      ? "Review warnings"
                      : "Blocked"}
                </Text>
              </div>

              {preview.security.findings.length > 0 ? (
                <ul className="flex max-h-40 flex-col gap-1.5 overflow-y-auto text-caption">
                  {preview.security.findings.map((finding, idx) => (
                    <li
                      key={`${finding.code}-${finding.path ?? idx}`}
                      className="rounded px-2 py-1 text-cream/90"
                    >
                      <span
                        className={
                          finding.severity === "critical" ? "text-tone-red" : "text-tone-amber"
                        }
                      >
                        {finding.severity === "critical" ? "Blocked: " : "Warning: "}
                      </span>
                      {finding.message}
                      {finding.path ? (
                        <span className="ml-1 font-mono text-micro text-muted">
                          ({finding.path})
                        </span>
                      ) : null}
                    </li>
                  ))}
                </ul>
              ) : null}

              {preview.extensions.length === 0 ? (
                <div className="flex items-center justify-between gap-2 pt-1">
                  <Text size="caption" tone="muted">
                    No Misty, Claude, MCP, or SKILL.md manifest detected.
                  </Text>
                  <Button
                    size="sm"
                    variant="quiet"
                    onClick={() => void handleCopyPrompt(preview.repoUrl)}
                  >
                    <Copy />
                    Copy AI prompt
                  </Button>
                </div>
              ) : null}

              {canAddPreview ? (
                <div className="flex justify-end pt-1">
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

          <div className="flex flex-col">
            {repos.length === 0 ? (
              <Text size="caption" tone="muted" className="py-3">
                No GitHub extension repos added yet. Paste a public repo URL above to scan and pull
                its MCP servers and skills.
              </Text>
            ) : (
              repos.map((repo) => (
                <div
                  key={repo.repoUrl}
                  className="flex items-center justify-between gap-3 border-b border-charcoal-border py-2.5 last:border-b-0"
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-1.5 text-sm font-medium text-cream">
                      <GitBranch className="size-3.5 text-muted" />
                      <span className="truncate">
                        {repo.owner}/{repo.repo}
                      </span>
                    </div>
                    <Text size="caption" tone="muted" className="font-mono">
                      {repo.commitSha.slice(0, 7)} · {repo.extensions.length} extension
                      {repo.extensions.length === 1 ? "" : "s"}
                    </Text>
                  </div>
                  <div className="flex shrink-0 items-center gap-1">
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
                  </div>
                </div>
              ))
            )}
          </div>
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
