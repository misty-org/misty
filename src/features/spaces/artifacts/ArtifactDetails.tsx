import { useEffect, useState } from "react";
import { Download, Eraser, Eye, FileText, Pencil, RotateCcw, Trash2, Upload } from "lucide-react";
import {
  ActionBar,
  Badge,
  CodeText,
  ListRow,
  MenuItem,
  MenuSeparator,
  notify,
  PaneLoading,
  PlaceholderIcon,
  PropertyList,
  RenameItemDialog,
  RowGroupSection,
  RowGroupStack,
  SidePanel,
  Text,
  useConfirmDelete,
  type ActionBarItem,
  type PropertyListItem,
} from "@misty/ui";
import { pickFile } from "@/shared/lib/file_pick";
import { opensInDocs } from "@/features/spaces/docs/docs_route";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact, announceArtifactDeleted } from "./artifact_events";
import {
  artifactKind,
  artifactKindIcons,
  artifactKindNames,
  formatArtifactBytes,
  formatArtifactDate,
  type ArtifactKind,
} from "./artifact_kinds";
import type { Artifact, ArtifactVersion } from "./artifact_types";
import { useArtifactContent } from "./use_artifact_content";

export interface ArtifactNames {
  agent(id: string): string;
  project(id: string): string;
  member(id: string): string;
}

const failureText = (cause: unknown, fallback: string) =>
  cause instanceof Error && cause.message ? cause.message : fallback;

const previewKinds = new Set<ArtifactKind>(["image", "video", "audio", "text", "data", "sheet"]);
const textKinds = new Set<ArtifactKind>(["text", "data", "sheet"]);

function ArtifactPreview(props: { artifact: Artifact; version: number }) {
  const { artifact, version } = props;
  const kind = artifactKind(artifact);
  const asText = textKinds.has(kind);
  const content = useArtifactContent(artifact.space_id, artifact.id, version, asText);
  if (!previewKinds.has(kind))
    return (
      <div className="grid h-40 place-items-center">
        <PlaceholderIcon icon={artifactKindIcons[kind]} />
      </div>
    );
  if (content.state !== "ready")
    return (
      <div className="grid h-40 place-items-center">
        <PaneLoading
          inline
          label="Loading the preview"
          what="the preview"
          error={content.state === "failed" ? content.error : null}
          onRetry={content.retry}
        />
      </div>
    );
  if (kind === "image")
    return (
      <img
        src={content.url}
        alt={artifact.name}
        className="max-h-80 w-full object-contain"
        draggable={false}
      />
    );
  if (kind === "video")
    return <video src={content.url} controls className="max-h-80 w-full" />;
  if (kind === "audio") return <audio src={content.url} controls className="w-full" />;
  if (content.text === undefined)
    return (
      <div className="grid h-40 place-items-center">
        <PlaceholderIcon icon={artifactKindIcons[kind]} />
      </div>
    );
  if (kind === "text")
    return (
      <Text size="meta" wrap className="max-h-80 overflow-y-auto whitespace-pre-wrap">
        {content.text}
      </Text>
    );
  return <CodeText className="max-h-80 overflow-y-auto">{content.text}</CodeText>;
}

function useArtifactVersions(artifact: Artifact) {
  const [versions, setVersions] = useState<ArtifactVersion[] | null>(null);
  const [error, setError] = useState("");
  const [round, setRound] = useState(0);
  useEffect(() => {
    let live = true;
    setError("");
    void artifactsAPI.versions(artifact.space_id, artifact.id).then(
      (found) => {
        if (live) setVersions([...found].sort((a, b) => b.version - a.version));
      },
      (cause: unknown) => {
        if (live) setError(failureText(cause, "The versions couldn't load."));
      },
    );
    return () => {
      live = false;
    };
  }, [artifact.space_id, artifact.id, artifact.current_version, artifact.version_count, round]);
  return { versions, error, reload: () => setRound((value) => value + 1) };
}

export function ArtifactDetails(props: {
  artifact: Artifact;
  names: ArtifactNames;
  manages: boolean;
  version?: number;
  /** Opens the artifact in Docs; without it, Markdown files have no Open in Docs action. */
  onOpenDocs?(artifact: Artifact): void;
  onClose(): void;
}) {
  const { artifact, names, manages, onClose, onOpenDocs } = props;
  const spaceId = artifact.space_id;
  const [shown, setShown] = useState(props.version ?? artifact.current_version);
  const [renaming, setRenaming] = useState(false);
  const [busy, setBusy] = useState(false);
  const { versions, error, reload } = useArtifactVersions(artifact);
  const { confirm, dialog } = useConfirmDelete();

  const pinned = props.version;
  useEffect(() => {
    setShown(pinned ?? artifact.current_version);
  }, [artifact.id, artifact.current_version, pinned]);

  const kind = artifactKind(artifact);
  const madeBy = artifact.agent_id
    ? names.agent(artifact.agent_id)
    : names.member(artifact.created_by);

  const facts: PropertyListItem[] = [
    { label: "Kind", value: artifactKindNames[kind] },
    { label: "Size", value: formatArtifactBytes(artifact.size) },
    { label: "Versions", value: String(artifact.version_count) },
    { label: "Made by", value: madeBy || "Someone in this Space" },
    ...(artifact.project_id
      ? [{ label: "Project", value: names.project(artifact.project_id) || "A project" }]
      : []),
    { label: "Updated", value: formatArtifactDate(artifact.updated_at) },
  ];

  const run = async (work: () => Promise<Artifact | void>, failed: string) => {
    setBusy(true);
    try {
      const changed = await work();
      if (changed) announceArtifact(changed);
      reload();
    } catch (cause) {
      notify({ message: failureText(cause, failed), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  const download = (version?: number) =>
    void artifactsAPI
      .download(spaceId, artifact, version)
      .catch((cause: unknown) =>
        notify({ message: failureText(cause, `${artifact.name} couldn't be downloaded.`), tone: "error" }),
      );

  const saveNewVersion = async () => {
    const file = await pickFile({ title: `Choose the new version of ${artifact.name}` });
    if (!file) return;
    await run(
      () => artifactsAPI.saveVersion(spaceId, artifact.id, file),
      "The new version couldn't be saved.",
    );
  };

  const restore = (version: ArtifactVersion) =>
    run(
      () => artifactsAPI.restoreVersion(spaceId, artifact.id, version.version),
      "That version couldn't be restored.",
    );

  const removeVersion = async (version: ArtifactVersion) => {
    const got: { updated?: Awaited<ReturnType<typeof artifactsAPI.get>> } = {};
    const done = await confirm({
      title: `Delete version ${version.version}?`,
      what: "This version of the artifact is deleted for everyone. This can't be undone.",
      onConfirm: async () => {
        await artifactsAPI.removeVersion(spaceId, artifact.id, version.version);
        got.updated = await artifactsAPI.get(spaceId, artifact.id);
      },
    });
    if (!done) return;
    if (shown === version.version) setShown(artifact.current_version);
    if (got.updated) announceArtifact(got.updated);
    reload();
  };

  const clearHistory = async () => {
    const got: { cleared?: Awaited<ReturnType<typeof artifactsAPI.clearHistory>> } = {};
    const done = await confirm({
      title: "Clear this artifact's history?",
      what: "Every version but the current one is deleted for everyone. This can't be undone.",
      confirmLabel: "Clear history",
      onConfirm: async () => {
        got.cleared = await artifactsAPI.clearHistory(spaceId, artifact.id);
      },
    });
    if (!done) return;
    if (got.cleared) announceArtifact(got.cleared);
    setShown(artifact.current_version);
    reload();
  };

  const remove = () =>
    void confirm({
      title: `Delete "${artifact.name}"?`,
      what: "It and all its versions are deleted for everyone in this Space. This can't be undone.",
      onConfirm: async () => {
        await artifactsAPI.remove(spaceId, artifact.id);
        announceArtifactDeleted(spaceId, artifact.id);
        onClose();
      },
    });

  const actions: ActionBarItem[] = [
    ...(onOpenDocs && opensInDocs(artifact)
      ? [
          {
            id: "docs",
            icon: FileText,
            label: "Open in Docs",
            priority: 6,
            onSelect: () => onOpenDocs(artifact),
          },
        ]
      : []),
    { id: "download", icon: Download, label: "Download", priority: 5, onSelect: () => download() },
    {
      id: "version",
      icon: Upload,
      label: "Save a new version",
      priority: 4,
      disabled: busy,
      onSelect: () => void saveNewVersion(),
    },
    { id: "rename", icon: Pencil, label: "Rename", priority: 3, onSelect: () => setRenaming(true) },
    ...(manages
      ? [
          {
            id: "clear",
            icon: Eraser,
            label: "Clear history",
            priority: 1,
            disabled: busy || artifact.version_count < 2,
            onSelect: () => void clearHistory(),
          },
          {
            id: "delete",
            icon: Trash2,
            label: "Delete",
            priority: 2,
            variant: "danger" as const,
            onSelect: remove,
          },
        ]
      : []),
  ];

  return (
    <SidePanel label={`Details of ${artifact.name}`} name={artifact.name} onClose={onClose}>
      <RowGroupStack className="p-4">
        <ArtifactPreview key={`${artifact.id}:${shown}`} artifact={artifact} version={shown} />
        <ActionBar label="Artifact actions" items={actions} />
        <PropertyList layout="grouped" label="Artifact details" items={facts} />
        <RowGroupSection title="Versions">
          {versions === null ? (
            error ? (
              <ListRow
                label={error}
                menu={<MenuItem icon={RotateCcw} label="Try again" onSelect={reload} />}
              />
            ) : (
              <PaneLoading inline label="Loading the versions" />
            )
          ) : (
            versions.map((version) => {
              const current = version.version === artifact.current_version;
              const by = version.saved_by_agent_id
                ? names.agent(version.saved_by_agent_id)
                : names.member(version.saved_by_user_id);
              return (
                <ListRow
                  key={version.version}
                  label={formatArtifactDate(version.created_at) || `Version ${version.version}`}
                  description={[by, formatArtifactBytes(version.size)].filter(Boolean).join(", ")}
                  badge={current ? <Badge variant="secondary">Current</Badge> : undefined}
                  selected={version.version === shown}
                  onOpen={() => setShown(version.version)}
                  menuLabel={`Actions for version ${version.version}`}
                  menu={
                    <>
                      <MenuItem icon={Eye} label="Open" onSelect={() => setShown(version.version)} />
                      <MenuItem
                        icon={Download}
                        label="Download"
                        onSelect={() => download(version.version)}
                      />
                      {current ? null : (
                        <>
                          <MenuItem
                            icon={RotateCcw}
                            label="Restore"
                            disabled={busy}
                            onSelect={() => void restore(version)}
                          />
                          {manages ? (
                            <>
                              <MenuSeparator />
                              <MenuItem
                                icon={Trash2}
                                label="Delete"
                                danger
                                onSelect={() => void removeVersion(version)}
                              />
                            </>
                          ) : null}
                        </>
                      )}
                    </>
                  }
                />
              );
            })
          )}
        </RowGroupSection>
      </RowGroupStack>
      {renaming ? (
        <RenameItemDialog
          key={artifact.id}
          title="Rename artifact"
          initialName={artifact.name}
          onConfirm={async (name) => {
            announceArtifact(await artifactsAPI.rename(spaceId, artifact.id, name));
          }}
          onClose={() => setRenaming(false)}
        />
      ) : null}
      {dialog}
    </SidePanel>
  );
}
