import { FileText, Folder, GitBranch } from "lucide-react";
import { useEffect, useState } from "react";
import {
  Badge,
  ChoiceGroup,
  EmptyState,
  ListRow,
  PaneLoading,
  StackPage,
  Surface,
  Text,
  useStack,
} from "@misty/ui";
import {
  hostGetChanges,
  hostListFolder,
  hostReadFile,
  type HostChangesResult,
  type HostFolderEntry,
} from "@/features/account";
import { errorText } from "@/shared/lib/format";
import { MobilePageWrapper } from "@/shared/platform/MobileSurface";

function baseName(path: string): string {
  const parts = path.replace(/[\\/]+$/, "").split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

function joinPath(dir: string, name: string): string {
  return dir.endsWith("/") || dir.endsWith("\\") ? `${dir}${name}` : `${dir}/${name}`;
}

function RemoteFileScreen({ hostId, path }: { hostId: string; path: string }) {
  const [content, setContent] = useState<string | null>(null);
  const [truncated, setTruncated] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    let active = true;
    void hostReadFile(hostId, path)
      .then((res) => {
        if (!active) return;
        setContent(res.text);
        setTruncated(res.truncated);
      })
      .catch((reason: unknown) => {
        if (active) setError(errorText(reason));
      });
    return () => {
      active = false;
    };
  }, [hostId, path]);

  return (
    <StackPage>
      <MobilePageWrapper
        title={baseName(path)}
        end={truncated ? <Badge>Truncated</Badge> : undefined}
      >
        <div className="px-3 pt-2 pb-8">
          {error ? (
            <EmptyState title="File couldn't open" line={error} />
          ) : content === null ? (
            <PaneLoading label="Reading file" />
          ) : (
            <Surface tone="card" radius="xl" className="p-3">
              <Text wrap size="meta" className="m-0 whitespace-pre-wrap break-words">
                {content || "(Empty file)"}
              </Text>
            </Surface>
          )}
        </div>
      </MobilePageWrapper>
    </StackPage>
  );
}

export function RemoteFolderScreen({ hostId, path }: { hostId: string; path: string }) {
  const stack = useStack();
  const [mode, setMode] = useState<"files" | "changes">("files");
  const [entries, setEntries] = useState<HostFolderEntry[] | null>(null);
  const [changes, setChanges] = useState<HostChangesResult | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    let active = true;
    setError("");
    if (mode === "files") {
      setEntries(null);
      void hostListFolder(hostId, path)
        .then((res) => {
          if (!active) return;
          const sorted = [...res.entries].sort(
            (a, b) =>
              Number(b.kind === "dir") - Number(a.kind === "dir") || a.name.localeCompare(b.name),
          );
          setEntries(sorted);
        })
        .catch((reason: unknown) => {
          if (active) setError(errorText(reason));
        });
    } else {
      setChanges(null);
      void hostGetChanges(hostId, path)
        .then((res) => {
          if (active) setChanges(res);
        })
        .catch((reason: unknown) => {
          if (active) setError(errorText(reason));
        });
    }
    return () => {
      active = false;
    };
  }, [hostId, path, mode]);

  return (
    <StackPage>
      <MobilePageWrapper title={baseName(path)}>
        <div className="flex flex-col gap-3 px-3 pt-2 pb-8">
          <ChoiceGroup
            label="Folder view"
            value={mode}
            options={[
              { value: "files", label: "Files" },
              { value: "changes", label: "Git changes" },
            ]}
            onChange={(value) => setMode(value === "changes" ? "changes" : "files")}
          />

          {error ? (
            <EmptyState title="Couldn't load folder" line={error} />
          ) : mode === "files" ? (
            entries === null ? (
              <PaneLoading label="Loading folder" />
            ) : entries.length === 0 ? (
              <EmptyState title="Folder is empty" />
            ) : (
              <Surface tone="card" radius="xl" className="flex flex-col overflow-hidden">
                {entries.map((entry) => {
                  const full = joinPath(path, entry.name);
                  return (
                    <ListRow
                      key={entry.name}
                      leading={entry.kind === "dir" ? Folder : FileText}
                      label={entry.name}
                      onClick={() =>
                        stack?.push({
                          key: `remote-${entry.kind}:${full}`,
                          title: entry.name,
                          render: () =>
                            entry.kind === "dir" ? (
                              <RemoteFolderScreen hostId={hostId} path={full} />
                            ) : (
                              <RemoteFileScreen hostId={hostId} path={full} />
                            ),
                        })
                      }
                    />
                  );
                })}
              </Surface>
            )
          ) : changes === null ? (
            <PaneLoading label="Loading Git changes" />
          ) : (
            <div className="flex flex-col gap-3">
              {changes.git ? (
                <Surface
                  tone="card"
                  radius="xl"
                  className="flex items-center justify-between gap-2 p-3"
                >
                  <div className="flex min-w-0 items-center gap-2">
                    <GitBranch aria-hidden />
                    <Text size="control" weight="medium">
                      {changes.git.branch || changes.git.repo_name}
                    </Text>
                  </div>
                  <Badge>{`${changes.files.length} changed`}</Badge>
                </Surface>
              ) : null}

              {changes.files.length === 0 ? (
                <EmptyState title="Working tree is clean" />
              ) : (
                <Surface tone="card" radius="xl" className="flex flex-col overflow-hidden">
                  {changes.files.map((file) => (
                    <ListRow
                      key={file.path}
                      label={file.path}
                      trailing={<Badge>{file.status || "M"}</Badge>}
                    />
                  ))}
                </Surface>
              )}

              {changes.diff ? (
                <Surface tone="card" radius="xl" className="p-3">
                  <Text wrap size="meta" className="m-0 whitespace-pre-wrap break-all">
                    {changes.diff}
                  </Text>
                </Surface>
              ) : null}
            </div>
          )}
        </div>
      </MobilePageWrapper>
    </StackPage>
  );
}
