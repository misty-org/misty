import { useEffect, useState } from "react";
import { Copy, Globe, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  PaneLoading,
  Text,
  notify,
} from "@misty/ui";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import type { Artifact, PublishedArtifact } from "./artifact_types";

const genericMimes = new Set(["", "text/plain", "application/octet-stream"]);

export function isPublishableArtifact(artifact: Pick<Artifact, "mime" | "name">): boolean {
  const mime = artifact.mime.split(";")[0]?.trim().toLowerCase() ?? "";
  const lowerName = artifact.name.trim().toLowerCase();
  if (mime === "text/html") return true;
  if (mime === "text/markdown" || mime === "text/x-markdown") return true;
  if (!genericMimes.has(mime)) return false;
  return (
    lowerName.endsWith(".html") ||
    lowerName.endsWith(".htm") ||
    lowerName.endsWith(".md") ||
    lowerName.endsWith(".markdown")
  );
}

const errorMessage = (cause: unknown, fallback: string) =>
  cause instanceof Error && cause.message ? cause.message : fallback;

export function PublishArtifactDialog({
  artifact,
  version,
  manages,
}: {
  artifact: Artifact;
  version: number;
  manages: boolean;
}) {
  const publishable = isPublishableArtifact(artifact);
  const canOpen = publishable && Boolean(artifact.space_id);
  const [open, setOpen] = useState(false);
  const [title, setTitle] = useState(artifact.name);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [configured, setConfigured] = useState(true);
  const [publications, setPublications] = useState<PublishedArtifact[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setTitle(artifact.name);
  }, [artifact.id, artifact.name]);

  useEffect(() => {
    if (!open || !artifact.space_id) return;
    let active = true;
    setLoading(true);
    setError(null);
    void artifactsAPI
      .listPublications(artifact.space_id, artifact.id)
      .then((result) => {
        if (!active) return;
        setPublications(result.publications);
        setConfigured(result.configured);
      })
      .catch((cause: unknown) => {
        if (!active) return;
        setError(errorMessage(cause, "Public links couldn't be loaded."));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [open, artifact.space_id, artifact.id]);

  const handlePublish = async () => {
    if (!artifact.space_id) return;
    setBusy(true);
    setError(null);
    try {
      const created = await artifactsAPI.publish(artifact.space_id, artifact.id, {
        version,
        title: title.trim() || artifact.name,
      });
      setPublications((prev) => [created, ...prev]);
      notify({ message: "Public link created." });
    } catch (cause: unknown) {
      setError(errorMessage(cause, "This artifact couldn't be published."));
    } finally {
      setBusy(false);
    }
  };

  const handleRevoke = async (slug: string) => {
    if (!artifact.space_id) return;
    setBusy(true);
    setError(null);
    try {
      await artifactsAPI.revokePublication(artifact.space_id, artifact.id, slug);
      setPublications((prev) => prev.filter((item) => item.slug !== slug));
      notify({ message: "Public link revoked." });
    } catch (cause: unknown) {
      setError(errorMessage(cause, "That public link couldn't be revoked."));
    } finally {
      setBusy(false);
    }
  };

  const handleCopy = async (url: string) => {
    try {
      await navigator.clipboard?.writeText(url);
      notify({ message: "Public link saved to clipboard." });
    } catch {
      notify({ message: "Copy the URL directly from the list.", tone: "error" });
    }
  };

  return (
    <>
      <div className="flex flex-col gap-2 rounded-lg border border-edge bg-surface-subtle/40 p-3">
        <div className="flex items-center justify-between gap-2">
          <Text size="meta" weight="medium">
            Public publishing
          </Text>
          {publishable ? null : <Badge>HTML or Markdown</Badge>}
        </div>
        <Text size="meta" tone="muted" wrap>
          {publishable
            ? "Share a read-only snapshot on an isolated, sandboxed web origin."
            : "Only HTML and Markdown artifacts can be published to a public web link."}
        </Text>
        <div>
          <Button
            size="sm"
            variant="secondary"
            disabled={!canOpen}
            onClick={() => setOpen(true)}
          >
            Publish to web
          </Button>
        </div>
      </div>

      <Dialog open={open} onOpenChange={(next) => !next && !busy && setOpen(false)}>
        <DialogContent size="md" layout="scroll">
          <DialogHeader>
            <DialogTitle>Publish to web</DialogTitle>
            <DialogDescription>
              Anyone with the link can read version {version} of {artifact.name}. Pages are served
              from an isolated, sandboxed origin with scripts disabled.
            </DialogDescription>
          </DialogHeader>

          <DialogBody className="flex flex-col gap-4">
            {!configured && !loading ? (
              <div className="rounded-lg border border-edge bg-surface-subtle/50 p-3">
                <Text size="meta" tone="muted" wrap>
                  Public publishing is not configured on this server. Set
                  MISTY_PUBLIC_ARTIFACTS_ORIGIN on the server to host public artifacts.
                </Text>
              </div>
            ) : null}

            <div className="flex flex-col gap-2">
              <Text size="meta" weight="medium">
                Page title
              </Text>
              <div className="flex items-center gap-2">
                <Input
                  aria-label="Page title"
                  value={title}
                  onChange={(event) => setTitle(event.target.value)}
                  placeholder={artifact.name}
                  disabled={busy || loading || !configured}
                />
                <Button
                  size="sm"
                  variant="primary"
                  disabled={busy || loading || !configured}
                  onClick={() => void handlePublish()}
                >
                  <Globe aria-hidden="true" />
                  Create public link
                </Button>
              </div>
            </div>

            {error ? (
              <Text size="meta" tone="danger" wrap>
                {error}
              </Text>
            ) : null}

            <div className="flex flex-col gap-2">
              <Text size="meta" weight="medium">
                Active public links
              </Text>
              {loading ? (
                <PaneLoading inline label="Checking public links" />
              ) : publications.length === 0 ? (
                <Text size="meta" tone="muted" wrap>
                  No public links yet for this artifact.
                </Text>
              ) : (
                <ul className="flex flex-col gap-2">
                  {publications.map((pub) => (
                    <li
                      key={pub.slug}
                      className="flex flex-col gap-1.5 rounded-lg border border-edge bg-surface-subtle/30 p-2.5"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <Text size="meta" weight="medium" wrap>
                          {pub.title}
                        </Text>
                        <Badge>Version {pub.version}</Badge>
                      </div>
                      {pub.url ? (
                        <Text size="meta" tone="muted" className="break-all" wrap>
                          {pub.url}
                        </Text>
                      ) : null}
                      <div className="flex items-center gap-2">
                        {pub.url ? (
                          <Button
                            size="sm"
                            variant="secondary"
                            disabled={busy}
                            onClick={() => void handleCopy(pub.url)}
                          >
                            <Copy aria-hidden="true" />
                            Copy link
                          </Button>
                        ) : null}
                        <Button
                          size="sm"
                          variant="secondary"
                          disabled={busy}
                          aria-label={manages ? `Revoke ${pub.title}` : `Revoke ${pub.title}`}
                          onClick={() => void handleRevoke(pub.slug)}
                        >
                          <Trash2 aria-hidden="true" />
                          Revoke
                        </Button>
                      </div>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          </DialogBody>

          <DialogFooter>
            <Button size="sm" variant="secondary" disabled={busy} onClick={() => setOpen(false)}>
              Close
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
