import { useEffect, useState } from "react";
import { Download, Upload } from "lucide-react";
import {
  ArtifactHtmlPreview,
  ArtifactCopyLink,
  formatArtifactExpiry,
  Button,
  ErrorState,
  PaneLoading,
  SidePanel,
  Text,
  notify,
} from "@misty/ui";
import { readAPISessionGeneration } from "@/api/client/session";
import { assertGrant, copyArtifactLink } from "./artifact_links";
import type { Artifact } from "./artifact_types";
import { artifactKind, htmlArtifact } from "./artifact_kinds";
import { libraryAPI, type NamedGrant } from "./personal_library";
import { FileSharing, CopyToSpace } from "./PersonalFileSharing";

type Item = Artifact | NamedGrant;
type Preview = { url?: string; text?: string; failed?: boolean };

function FilePreview({
  item,
  version,
  access,
}: {
  item: Item;
  version: number;
  access?: AbortSignal;
}) {
  const [preview, setPreview] = useState<Preview>();
  const [attempt, retry] = useState(0);
  const [revoked, setRevoked] = useState<AbortSignal>();
  const kind = artifactKind(item);
  useEffect(() => {
    const request = new AbortController();
    const abort = () => {
      request.abort();
      setRevoked(access);
      setPreview(undefined);
    };
    if (access?.aborted) return;
    access?.addEventListener("abort", abort);
    let url = "";
    setPreview(undefined);
    async function load() {
      const text =
        kind === "text" || kind === "data" || (kind === "sheet" && /\.(csv|tsv)$/i.test(item.name));
      const media =
        kind === "video" ||
        kind === "audio" ||
        /^image\/(png|jpeg|gif|webp|avif|bmp)$/i.test(item.mime);
      const limit = (text ? 1 : 16) * 1024 * 1024;
      const latest = "pinned" in item || item.current_version === version;
      if ((!text && !media) || (latest && item.size > limit)) return setPreview({});
      const blob = await libraryAPI.content(item, version, request.signal);
      if (request.signal.aborted) return;
      if (blob.size > limit) return setPreview({});
      if (text) {
        const value = await blob.text();
        if (!request.signal.aborted) setPreview({ text: value });
      } else {
        url = URL.createObjectURL(blob.slice(0, blob.size, item.mime));
        setPreview({ url });
      }
    }
    void load().catch(() => {
      if (!request.signal.aborted) setPreview({ failed: true });
    });
    return () => {
      access?.removeEventListener("abort", abort);
      request.abort();
      if (url) URL.revokeObjectURL(url);
    };
  }, [item, version, kind, access, attempt]);
  if (access && (access.aborted || access === revoked))
    return (
      <Text wrap tone="muted">
        Access to this version has changed.
      </Text>
    );
  if (!preview) return <PaneLoading inline label="Opening preview" />;
  if (preview.failed)
    return (
      <ErrorState
        title="Can’t open this version"
        action={{ label: "Try again", onClick: () => retry((n) => n + 1) }}
      />
    );
  if (preview.text !== undefined && htmlArtifact(item))
    return <ArtifactHtmlPreview name={item.name} text={preview.text} />;
  if (preview.text !== undefined)
    return (
      <Text size="meta" wrap className="max-h-80 overflow-y-auto whitespace-pre-wrap break-words">
        {preview.text}
      </Text>
    );
  if (!preview.url)
    return (
      <Text tone="muted" wrap>
        Download the file to open this version.
      </Text>
    );
  if (kind === "audio") return <audio src={preview.url} controls className="w-full" />;
  if (kind === "video") return <video src={preview.url} controls className="max-h-80 w-full" />;
  return (
    <img
      alt={item.name}
      src={preview.url}
      className="max-h-80 w-full object-contain"
      onError={() => setPreview({})}
    />
  );
}

export function PersonalFileDetails({
  item,
  close,
  access,
  upload,
  busy,
  sharingDisabled,
}: {
  item: Item;
  close: () => void;
  access?: AbortSignal;
  upload: (item: Artifact) => void;
  busy: boolean;
  sharingDisabled: boolean;
}) {
  const grant = "pinned" in item;
  const [generation] = useState(readAPISessionGeneration);
  const latest = grant ? item.version : item.current_version;
  const [version, setVersion] = useState(latest);
  const [downloading, setDownloading] = useState(false);
  async function download() {
    setDownloading(true);
    try {
      if (grant) {
        if (!access) return;
        assertGrant(item, generation, access, false);
      }
      await libraryAPI.download(item, version, access);
    } catch {
      if (!access?.aborted)
        notify({
          message: "Couldn’t download this version. Check your access and try again.",
          tone: "error",
        });
    } finally {
      setDownloading(false);
    }
  }
  return (
    <SidePanel label={"Details of " + item.name} name={item.name} onClose={close}>
      <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-4">
        {grant && (
          <Text tone="muted" size="meta" wrap>
            {item.pinned ? "Pinned" : "Live"} version {version} from @{item.owner_name} (read only).{" "}
            {formatArtifactExpiry(item.expires_at)}.
          </Text>
        )}
        {!grant && (
          <div className="flex min-w-0 items-center gap-2">
            <Text size="meta" tone="muted" className="flex-1">
              Version {version} of {latest}
            </Text>
            {latest > 1 && (
              <>
                <Button
                  size="md"
                  variant="quiet"
                  disabled={version === 1 || busy}
                  onClick={() => setVersion(version - 1)}
                >
                  Older
                </Button>
                <Button
                  size="md"
                  variant="quiet"
                  disabled={version === latest || busy}
                  onClick={() => setVersion(version + 1)}
                >
                  Newer
                </Button>
              </>
            )}
          </div>
        )}
        <FilePreview key={version} item={item} version={version} access={access} />
        <div className="grid grid-cols-1 gap-2">
          <Button
            size="md"
            variant="secondary"
            disabled={downloading}
            onClick={() => void download()}
          >
            <Download />
            Download
          </Button>
          {grant && access && (
            <ArtifactCopyLink
              label={item.name}
              disabled={access.aborted}
              onCopy={() => copyArtifactLink(item, generation, access, false)}
            />
          )}
          {!grant && version === latest && (
            <Button size="md" variant="secondary" disabled={busy} onClick={() => upload(item)}>
              <Upload />
              Upload new version
            </Button>
          )}
          {!grant && <CopyToSpace key={version} item={item} version={version} />}
        </div>
        {!grant && !sharingDisabled && <FileSharing item={item} version={version} />}
      </div>
    </SidePanel>
  );
}
