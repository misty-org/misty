import { useEffect, useMemo, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import type { Awareness } from "y-protocols/awareness";
import type * as Y from "yjs";
import { ErrorState, FramedPage, PaneLoading, notify } from "@misty/ui";
import {
  CanvasEditor,
  refreshAssets,
  sendToEditor,
  type CanvasHostApi,
  type CanvasUser,
} from "@misty/ui/canvas";
import { useAuth } from "@/features/account";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "@/features/spaces/artifacts/artifact_events";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { OfficePresenceOverlay } from "@/features/spaces/rooms/OfficePresenceOverlay";
import { roomTitle } from "@/features/spaces/rooms/RoomBar";
import { ARTIFACT_SCHEME } from "@/features/spaces/rooms/use_artifact_images";
import { useJsonRoom } from "@/features/spaces/rooms/use_json_room";
import { useTaskPeople } from "@/features/spaces/tasks/TaskFace";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { personColor } from "@/shared/lib/person_tone";
import { canvasApi, canvasExportPort } from "./canvas_api";
import { canvasAssetVersion, makeAssetResolver } from "./canvas_assets";
import { canvasCodec, canvasMeta } from "./canvas_codec";
import { unfurlCanvasLink } from "./canvas_unfurl";

const RENAME_AFTER_MS = 800;

export function CanvasPage({
  artifact,
  onRename,
}: {
  artifact: Artifact;
  onRename(name: string): Promise<void>;
}) {
  const opened = useJsonRoom(artifact, "canvas", canvasCodec);
  if (opened.state === "loading")
    return (
      <FramedPage>
        <PaneLoading label="Opening the canvas" what="the canvas" />
      </FramedPage>
    );
  if (opened.state === "failed")
    return (
      <FramedPage>
        <ErrorState
          title={`${roomTitle(artifact.name)} couldn't open`}
          line={opened.error}
          action={{ label: "Try again", onClick: opened.retry }}
        />
      </FramedPage>
    );
  return (
    <CanvasRoom
      artifact={artifact}
      doc={opened.doc}
      awareness={opened.awareness}
      editable={opened.editable}
      unsaved={opened.unsaved}
      onRename={onRename}
    />
  );
}

function useTitleAsName(
  doc: Y.Doc,
  artifact: Artifact,
  editable: boolean,
  onRename: (name: string) => Promise<void>,
) {
  const rename = useRef(onRename);
  rename.current = onRename;
  const current = useRef(artifact.name);
  current.current = artifact.name;
  useEffect(() => {
    if (!editable) return undefined;
    const meta = canvasMeta(doc);
    let timer = 0;
    const update = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        const title = String(meta.get("title") ?? "").trim();
        if (title && title !== roomTitle(current.current))
          void rename.current(title).catch(() => undefined);
      }, RENAME_AFTER_MS);
    };
    meta.observe(update);
    return () => {
      window.clearTimeout(timer);
      meta.unobserve(update);
    };
  }, [doc, editable]);
}

function useBlockFromAddress(loaded: boolean) {
  const { hash } = useLocation();
  const block = new URLSearchParams(hash.replace(/^#/, "")).get("block");
  useEffect(() => {
    if (!loaded || !block || block.length > 128) return;
    sendToEditor("Action_ScrollToBlock", { blockId: block });
  }, [block, loaded]);
}

function CanvasRoom(props: {
  artifact: Artifact;
  doc: Y.Doc;
  awareness: Awareness | null;
  editable: boolean;
  unsaved: boolean;
  onRename(name: string): Promise<void>;
}) {
  const { artifact, doc, editable } = props;
  const spaceId = artifact.space_id;
  const { user } = useAuth();
  const known = useTaskPeople(spaceId);
  const members = useRef<CanvasUser[]>([]);
  members.current = known.members.map((member) => ({
    id: member.user_id,
    name: member.name,
    color: personColor(member.user_id),
  }));
  useTitleAsName(doc, artifact, editable, props.onRename);
  const [loaded, setLoaded] = useState(false);
  useBlockFromAddress(loaded);

  const assets = useMemo(() => makeAssetResolver(spaceId), [spaceId]);
  useEffect(() => () => assets.dispose(), [assets]);
  useEffect(() => canvasAssetVersion.subscribe(() => refreshAssets()), []);

  const title = useRef(roomTitle(artifact.name));
  title.current = roomTitle(artifact.name);
  const latestArtifact = useRef(artifact);
  latestArtifact.current = artifact;
  const navigate = useNavigate();
  const me = user
    ? { id: user.id, name: user.username, color: personColor(user.id) }
    : { id: "me", name: "You", color: personColor("me") };
  const api = useMemo(
    () =>
      canvasApi({
        spaceId,
        artifact: () => latestArtifact.current,
        doc,
        me: { id: me.id, name: me.name },
        editable,
      }),
    [spaceId, doc, me.id, me.name, editable],
  );
  const host = useMemo<CanvasHostApi>(
    () => ({
      async upload(file, onProgress) {
        const saved = await artifactsAPI.create(spaceId, file.name, file, {
          mime: file.type || undefined,
        });
        announceArtifact(saved);
        onProgress?.(1);
        return {
          url: `${ARTIFACT_SCHEME}${saved.id}`,
          mime: file.type || "application/octet-stream",
          size: file.size,
          name: file.name,
        };
      },
      exportFile(format, shownTitle) {
        const exporter = canvasExportPort.maybe();
        if (!exporter) {
          notify({ message: "Canvas export is available on desktop." });
          return;
        }
        void exporter(format, doc, shownTitle || title.current).catch(() =>
          notify({ message: "Couldn't export the canvas.", tone: "error" }),
        );
      },
      members: async (query) => {
        const q = query.trim().toLowerCase();
        return members.current.filter((person) => !q || person.name.toLowerCase().includes(q));
      },
      resolveAsset: (src) => assets.resolve(src),
      unfurl: unfurlCanvasLink,
      linkClick: (url) => void openExternalLink(url),
      api,
      message(id, values) {
        if (id === "App_LoadingStatus" && values.Status === "Document_Loaded") setLoaded(true);
        if (
          id !== "UI_OpenFile" ||
          typeof values.fileId !== "string" ||
          values.fileId === latestArtifact.current.id
        )
          return;
        const block = typeof values.blockId === "string" ? `#block=${values.blockId}` : "";
        void navigate(
          `/spaces/${encodeURIComponent(spaceId)}/canvas/${encodeURIComponent(values.fileId)}${block}`,
        );
      },
    }),
    [spaceId, doc, assets, api, navigate],
  );

  return (
    <div className="relative size-full min-h-0 overflow-hidden">
      <OfficePresenceOverlay spaceId={artifact.space_id} artifactId={artifact.id} peers={[]} />
      <CanvasEditor
        doc={doc}
        awareness={props.awareness ?? undefined}
        user={me}
        role={editable ? "edit" : "view"}
        unsaved={editable ? props.unsaved : undefined}
        file={{ id: artifact.id, name: roomTitle(artifact.name) }}
        hostName="Misty"
        host={host}
        importFormats={editable ? ["md", "html", "csv", "drawio", "excalidraw", "xlsx", "ods"] : []}
      />
    </div>
  );
}
