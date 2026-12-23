import { useEffect, useState } from "react";
import { RotateCcw, SquareArrowOutUpRight } from "lucide-react";
import { IconButton, ListRow, RowGroupSection, RowTools, notify } from "@misty/ui";
import { disk } from "@/features/files";
import { formatBytes, formatDate, messageOf } from "./format";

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
  stamp,
}: {
  of: VersionsOf;
  settled: boolean;
  /** Changes when the file may have. */
  stamp: string;
}) {
  const [versions, setVersions] = useState<Shown[]>([]);
  const [busy, setBusy] = useState(false);
  const [round, setRound] = useState(0);
  const key = keyOf(of);

  useEffect(() => setVersions([]), [key]);
  useEffect(() => {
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
  }, [key, settled, round, stamp]);

  if (!versions.length) return null;

  const restore = async (version: Shown) => {
    setBusy(true);
    try {
      await restored(of, version.id);
      notify({ message: `Restored the version from ${formatDate(version.atMs)}.` });
      setRound((n) => n + 1);
    } catch (cause) {
      notify({ message: messageOf(cause, "That version couldn't be restored."), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  const open = async (version: Shown) => {
    try {
      const copy = await copied(of, version.id);
      await disk.open([copy], true);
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
            <RowTools>
              <IconButton label="Open a copy" onClick={() => void open(version)}>
                <SquareArrowOutUpRight />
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
