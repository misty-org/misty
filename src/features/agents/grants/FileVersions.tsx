import { useEffect, useState } from "react";
import { FolderOpen, RotateCcw } from "lucide-react";
import { IconButton, ListRow, RowGroupSection, RowTools, notify } from "@misty/ui";
import { disk } from "@/features/files";
import { revealInSystem } from "@/shared/platform/open_external_link";
import { formatArtifactBytes as formatBytes } from "@/features/spaces";

const dateFormat = new Intl.DateTimeFormat([], {
  month: "short",
  day: "numeric",
  year: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

const formatDate = (ms: number) => (Number.isFinite(ms) && ms > 0 ? dateFormat.format(ms) : "");

const messageOf = (cause: unknown, fallback: string) =>
  (cause instanceof Error ? cause.message : typeof cause === "string" ? cause : "").trim() ||
  fallback;

export type VersionsOf = { kind: "disk"; path: string };

interface Shown {
  id: number;
  atMs: number;
  size: number;
  by: string;
}

const WHO: Record<string, string> = {
  person: "You",
  agent: "An agent",
  files: "Files",
  sync: "Sync",
  saved: "A newer save",
};

const keyOf = (of: VersionsOf) => `disk:${of.path}`;

async function listed(of: VersionsOf): Promise<Shown[]> {
  const found = await disk.versions(of.path);
  return found.map((version) => ({
    id: version.id,
    atMs: version.atMs,
    size: version.size,
    by: `${WHO[version.who] ?? "Someone"} replaced it`,
  }));
}

const copied = (of: VersionsOf, id: number) => disk.versionCopy(of.path, id);

const restored = (of: VersionsOf, id: number) => disk.restoreVersion(of.path, id);

export function FileVersions({
  of,
  settled,
  onRestored,
}: {
  of: VersionsOf;
  settled: boolean;
  onRestored?(): void;
}) {
  const [versions, setVersions] = useState<Shown[]>([]);
  const [busy, setBusy] = useState(false);
  const [round, setRound] = useState(0);
  const key = keyOf(of);

  useEffect(() => {
    setVersions([]);
    if (!settled) return;
    let live = true;
    void listed(of).then(
      (found) => live && setVersions(found),
      () => undefined,
    );
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, settled, round]);

  if (!versions.length) return null;

  const restore = async (version: Shown) => {
    setBusy(true);
    try {
      await restored(of, version.id);
      notify({ message: `Restored the version from ${formatDate(version.atMs)}.` });
      setRound((n) => n + 1);
      onRestored?.();
    } catch (cause) {
      notify({ message: messageOf(cause, "That version couldn't be restored."), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  const open = async (version: Shown) => {
    try {
      const copy = await copied(of, version.id);
      await revealInSystem(copy);
    } catch (cause) {
      notify({ message: messageOf(cause, "That version couldn't be opened."), tone: "error" });
    }
  };

  return (
    <RowGroupSection title="Versions">
      {versions.map((version) => (
        <ListRow
          key={version.id}
          label={formatDate(version.atMs)}
          description={`${version.by}, ${formatBytes(version.size)}`}
          trailing={
            <RowTools reveal="hover">
              <IconButton label="Show a copy" onClick={() => void open(version)}>
                <FolderOpen />
              </IconButton>
              <IconButton label="Restore" disabled={busy} onClick={() => void restore(version)}>
                <RotateCcw />
              </IconButton>
            </RowTools>
          }
        />
      ))}
    </RowGroupSection>
  );
}
