import { useEffect, useState } from "react";
import { Download, ExternalLink, Eye, GitCompareArrows, RotateCcw, Trash2 } from "lucide-react";
import {
  ActivityItem,
  LibraryVisualPreview,
  ListRow,
  MenuItem,
  MenuSeparator,
  notify,
  PaneLoading,
  PropertyList,
  PullTab,
  PullTabBar,
  RowGroupStack,
  SidePanel,
  Text,
  useConfirmDelete,
  type PropertyListItem,
} from "@misty-ui/desktop";
import { PlaceRules } from "@features/spaces/permissions";
import { artifactsAPI } from "@features/spaces/api/artifacts";
import { isShared } from "@features/spaces/library/libraryShelf";
import { roomOf } from "@features/spaces/rooms/roomKinds";
import { requestOpenRoute } from "@shared/lib/openRoute";
import { announceArtifact } from "./artifactEvents";
import {
  artifactKind,
  htmlArtifact,
  artifactVisualKind,
  artifactTypeLabel,
  formatArtifactBytes,
  formatArtifactDate,
  formatArtifactRelativeDate,
} from "./artifactKinds";
import type { Artifact, ArtifactVersion } from "./artifactTypes";
import { ArtifactContentPreview } from "./ArtifactContentPreview";
import { ArtifactVersionDiffDialog } from "./ArtifactVersionDiffDialog";
import { docTypeMeta } from "./docTypes";
import { useArtifactThumbs } from "./useArtifactContent";
import { TaskPersonFace, useTaskPeople } from "@features/spaces/tasks/TaskFace";

export interface ArtifactNames {
  project(id: string): string;
  member(id: string): string;
}

const failureText = (cause: unknown, fallback: string) =>
  cause instanceof Error && cause.message ? cause.message : fallback;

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
  if (shown && htmlArtifact(artifact) && shown.size > 10 * 1024 * 1024)
    return (
      <Text tone="muted" wrap>
        Download this file to read it. HTML previews support files up to 10 MB.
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

function versionActorSuffix(version: ArtifactVersion): string {
  if (version.actor_kind === "agents") return " (several agents)";
  if (version.actor_kind === "agent" || version.actor_bot_id || version.actor_run_id) {
    return version.actor_agent_label ? ` (${version.actor_agent_label})` : " (agent)";
  }
  if (version.actor_kind === "external") return " (external)";
  return "";
}

function ArtifactActivity(props: {
  artifact: Artifact;
  versions: ArtifactVersion[] | null;
  error: string;
  manages: boolean;
  busy: boolean;
  onRetry(): void;
  onPreview(version: number): void;
  onCompare(version: number, baseVersion?: number): void;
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
    people.members.find((member) => member.user_id === version.saved_by_user_id)?.name ?? "Someone";
  return (
    <ul className="flex min-h-0 flex-col gap-4 overflow-y-auto p-3">
      {versions.map((version, index) => {
        const current = version.version === artifact.current_version;
        const parent = versions[index + 1];
        const chatId = version.actor_conversation_id;
        const botId = version.actor_bot_id;
        return (
          <ActivityItem
            key={version.version}
            face={<TaskPersonFace userId={version.saved_by_user_id || undefined} people={people} />}
            actor={`${nameOf(version)}${versionActorSuffix(version)}`}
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
                {parent ? (
                  <MenuItem
                    icon={GitCompareArrows}
                    label={`Compare with v${parent.version}`}
                    onSelect={() => props.onCompare(version.version, parent.version)}
                  />
                ) : null}
                {chatId || botId ? (
                  <MenuItem
                    icon={ExternalLink}
                    label="Open agent chat"
                    onSelect={() =>
                      requestOpenRoute(
                        botId
                          ? `/bots?bot=${encodeURIComponent(botId)}`
                          : `/build?thread=${encodeURIComponent(chatId ?? "")}`,
                      )
                    }
                  />
                ) : null}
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
  onClose(): void;
}) {
  const { artifact, names, manages, onClose } = props;
  const spaceId = artifact.space_id;
  const [shown, setShown] = useState(props.version ?? artifact.current_version);
  const [busy, setBusy] = useState(false);
  const [tab, setTab] = useState<"details" | "activity">("details");
  const [diffPair, setDiffPair] = useState<{ target: number; base?: number } | null>(null);
  const { versions, error, reload } = useArtifactVersions(artifact);
  const { confirm, dialog } = useConfirmDelete();

  const pinned = props.version;
  useEffect(() => {
    setShown(pinned ?? artifact.current_version);
  }, [artifact.id, artifact.current_version, pinned]);

  const madeBy = names.member(artifact.created_by);
  const typed = docTypeMeta(artifact.doc_type);

  const projects = artifact.project_id && names.project(artifact.project_id);
  const facts: PropertyListItem[] = [
    { label: "Type", value: typed ? typed.label : artifactTypeLabel(artifact) },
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
          onCompare={(target, base) => setDiffPair({ target, base })}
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
          {isShared(artifact) ? (
            <PlaceRules spaceId={artifact.space_id} kind="page" placeId={artifact.id} />
          ) : null}
        </RowGroupStack>
      )}
      {diffPair && versions ? (
        <ArtifactVersionDiffDialog
          open
          artifact={artifact}
          versions={versions}
          initialTargetVersion={diffPair.target}
          initialBaseVersion={diffPair.base}
          onClose={() => setDiffPair(null)}
        />
      ) : null}
      {dialog}
    </SidePanel>
  );
}
