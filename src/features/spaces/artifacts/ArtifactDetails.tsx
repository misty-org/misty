import { useEffect, useState } from "react";
import { Download, Eye, RotateCcw, Trash2 } from "lucide-react";
import {
  ActivityItem,
  ArtifactHtmlPreview,
  Badge,
  Button,
  CodeText,
  LibraryVisualPreview,
  ListRow,
  MenuItem,
  MenuSeparator,
  notify,
  PaneLoading,
  PlaceholderIcon,
  PropertyList,
  PullTab,
  PullTabBar,
  RowGroupStack,
  SidePanel,
  Text,
  useConfirmDelete,
  type PropertyListItem,
} from "@misty/ui";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { roomOf } from "@/features/spaces/rooms/room_kinds";
import { announceArtifact } from "./artifact_events";
import {
  artifactKind,
  htmlArtifact,
  artifactVisualKind,
  artifactKindIcons,
  artifactTypeLabel,
  formatArtifactBytes,
  formatArtifactDate,
  formatArtifactRelativeDate,
  type ArtifactKind,
} from "./artifact_kinds";
import type { Artifact, ArtifactVersion } from "./artifact_types";
import { useArtifactContent, useArtifactThumbs } from "./use_artifact_content";
import { PersonOrAgentFace, useTaskPeople } from "@/features/spaces/tasks/TaskFace";

export interface ArtifactNames {
  agent(id: string): string;
  project(id: string): string;
  member(id: string): string;
}

const failureText = (cause: unknown, fallback: string) =>
  cause instanceof Error && cause.message ? cause.message : fallback;

const previewKinds = new Set<ArtifactKind>(["image", "video", "audio", "text", "data", "sheet"]);
const textKinds = new Set<ArtifactKind>(["text", "data", "sheet"]);

function ArtifactPreview({
  artifact,
  version,
  size,
}: {
  artifact: Artifact;
  version: number;
  size?: number;
}) {
  const useCover =
    roomOf(artifact) !== null || artifactKind(artifact) === "pdf" || /\.pdf$/i.test(artifact.name);
  const shown =
    version === artifact.current_version
      ? artifact
      : size === undefined
        ? null
        : { ...artifact, current_version: version, size };
  const cover = useArtifactThumbs(useCover && shown ? [shown] : [])[artifact.id];
  if (useCover)
    return (
      <div className="grid aspect-video w-full place-items-center overflow-hidden">
        {cover ? (
          <img
            src={cover}
            alt={artifact.name}
            draggable={false}
            className="size-full object-cover object-top"
          />
        ) : (
          <LibraryVisualPreview kind={artifactVisualKind(artifact)} />
        )}
      </div>
    );
  if (shown && htmlArtifact(artifact) && shown.size > 1024 * 1024)
    return (
      <Text tone="muted" wrap>
        Download this file to read it. HTML previews support files up to 1 MB.
      </Text>
    );
  return (
    <ArtifactContentPreview
      key={JSON.stringify([artifact.space_id, artifact.id, version])}
      artifact={artifact}
      version={version}
    />
  );
}

function ArtifactContentPreview(props: { artifact: Artifact; version: number }) {
  const { artifact, version } = props;
  const kind = artifactKind(artifact);
  const asText = textKinds.has(kind);
  const html = htmlArtifact(artifact);
  const content = useArtifactContent(
    artifact.space_id,
    artifact.id,
    version,
    html ? "html" : asText,
  );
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
  if (kind === "video") return <video src={content.url} controls className="max-h-80 w-full" />;
  if (kind === "audio") return <audio src={content.url} controls className="w-full" />;
  if (html && content.text === undefined)
    return (
      <Text tone="muted" wrap>
        Download this file to read it. HTML previews support files up to 1 MB.
      </Text>
    );
  if (content.text === undefined)
    return (
      <div className="grid h-40 place-items-center">
        <PlaceholderIcon icon={artifactKindIcons[kind]} />
      </div>
    );
  if (html) return <ArtifactHtmlPreview name={artifact.name} text={content.text} />;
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

function ArtifactActivity(props: {
  artifact: Artifact;
  versions: ArtifactVersion[] | null;
  error: string;
  manages: boolean;
  busy: boolean;
  onRetry(): void;
  onPreview(version: number): void;
  onDownload(version: number): void;
  onRestore(version: ArtifactVersion): void;
  onDelete(version: ArtifactVersion): void;
}) {
  const { artifact, versions, error, manages, busy } = props;
  const people = useTaskPeople(artifact.space_id);
  if (versions === null)
    return error ? (
      <RowGroupStack className="min-h-0 overflow-y-auto p-3">
        <ListRow
          label={error}
          menu={<MenuItem icon={RotateCcw} label="Try again" onSelect={props.onRetry} />}
        />
      </RowGroupStack>
    ) : (
      <PaneLoading label="Loading the activity" />
    );
  const first = versions.reduce((low, version) => Math.min(low, version.version), Infinity);
  const nameOf = (version: ArtifactVersion) =>
    version.saved_by_agent_id
      ? (people.agents.find((agent) => agent.id === version.saved_by_agent_id)?.name ?? "An agent")
      : (people.members.find((member) => member.user_id === version.saved_by_user_id)?.name ??
        "Someone");
  return (
    <ul className="flex min-h-0 flex-col gap-4 overflow-y-auto p-3">
      {versions.map((version) => {
        const current = version.version === artifact.current_version;
        return (
          <ActivityItem
            key={version.version}
            face={
              <PersonOrAgentFace
                userId={version.saved_by_user_id || undefined}
                agentId={version.saved_by_agent_id || undefined}
                people={people}
              />
            }
            actor={nameOf(version)}
            action={version.version === first && first === 1 ? "made it" : "saved a new version"}
            subject={{
              label: `Version ${version.version}`,
              detail: current
                ? `${formatArtifactBytes(version.size)}, current`
                : formatArtifactBytes(version.size),
            }}
            at={formatArtifactRelativeDate(version.created_at)}
            atLabel={formatArtifactDate(version.created_at)}
            menuLabel={`Actions for version ${version.version}`}
            menu={() => (
              <>
                <MenuItem
                  icon={Eye}
                  label="Preview"
                  onSelect={() => props.onPreview(version.version)}
                />
                <MenuItem
                  icon={Download}
                  label="Download"
                  onSelect={() => props.onDownload(version.version)}
                />
                {current ? null : (
                  <>
                    <MenuItem
                      icon={RotateCcw}
                      label="Restore"
                      disabled={busy}
                      onSelect={() => props.onRestore(version)}
                    />
                    {manages ? (
                      <>
                        <MenuSeparator />
                        <MenuItem
                          icon={Trash2}
                          label="Delete"
                          danger
                          onSelect={() => props.onDelete(version)}
                        />
                      </>
                    ) : null}
                  </>
                )}
              </>
            )}
          />
        );
      })}
    </ul>
  );
}

export function ArtifactDetails(props: {
  artifact: Artifact;
  names: ArtifactNames;
  manages: boolean;
  version?: number;
  projectNames?: string;
  onClose(): void;
}) {
  const { artifact, names, manages, onClose } = props;
  const spaceId = artifact.space_id;
  const [shown, setShown] = useState(props.version ?? artifact.current_version);
  const [busy, setBusy] = useState(false);
  const [tab, setTab] = useState<"details" | "activity">("details");
  const { versions, error, reload } = useArtifactVersions(artifact);
  const { confirm, dialog } = useConfirmDelete();

  const pinned = props.version;
  useEffect(() => {
    setShown(pinned ?? artifact.current_version);
  }, [artifact.id, artifact.current_version, pinned]);

  const madeBy = artifact.agent_id
    ? names.agent(artifact.agent_id)
    : names.member(artifact.created_by);

  const projects =
    props.projectNames || (artifact.project_id && names.project(artifact.project_id));
  const facts: PropertyListItem[] = [
    { label: "Type", value: artifactTypeLabel(artifact) },
    { label: "Size", value: formatArtifactBytes(artifact.size) },
    { label: "Versions", value: String(artifact.version_count) },
    { label: "Made by", value: madeBy || "Someone in this Space" },
    ...(projects ? [{ label: "Project", value: projects }] : []),
    { label: "Updated", value: formatArtifactDate(artifact.updated_at) },
    ...(shown === artifact.current_version
      ? []
      : [{ label: "Showing", value: `Version ${shown}` }]),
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
    void artifactsAPI.download(spaceId, artifact, version).catch((cause: unknown) =>
      notify({
        message: failureText(cause, `${artifact.name} couldn't be downloaded.`),
        tone: "error",
      }),
    );

  const restore = (version: ArtifactVersion) =>
    void run(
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

  return (
    <SidePanel label={`Details of ${artifact.name}`} name={artifact.name} onClose={onClose}>
      <PullTabBar label="Artifact details" className="pt-2">
        <PullTab active={tab === "details"} label="Details" onSelect={() => setTab("details")} />
        <PullTab active={tab === "activity"} label="Activity" onSelect={() => setTab("activity")} />
      </PullTabBar>
      {tab === "activity" ? (
        <ArtifactActivity
          artifact={artifact}
          versions={versions}
          error={error}
          manages={manages}
          busy={busy}
          onRetry={reload}
          onPreview={(version) => {
            setShown(version);
            setTab("details");
          }}
          onDownload={download}
          onRestore={restore}
          onDelete={(version) => void removeVersion(version)}
        />
      ) : (
        <RowGroupStack className="min-h-0 overflow-y-auto p-3">
          <ArtifactPreview
            key={`${artifact.id}:${shown}`}
            artifact={artifact}
            version={shown}
            size={versions?.find((item) => item.version === shown)?.size}
          />
          <PropertyList layout="grouped" label="Artifact details" items={facts} />
          <div className="flex flex-col gap-2 rounded-lg border border-edge bg-surface-subtle/40 p-3">
            <div className="flex items-center justify-between gap-2">
              <Text size="meta" weight="medium">
                Public publishing
              </Text>
              <Badge>Coming soon</Badge>
            </div>
            <Text size="meta" tone="muted" wrap>
              Public HTML and Markdown artifact hosting on an isolated origin arrives after beta.
            </Text>
            <div>
              <Button size="sm" variant="secondary" disabled>
                Publish to web
              </Button>
            </div>
          </div>
        </RowGroupStack>
      )}
      {dialog}
    </SidePanel>
  );
}
