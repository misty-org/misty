import "@excalidraw/excalidraw/index.css";
import { useCallback, useEffect, useRef, useState } from "react";
import { MapPin, MessageSquare, Play } from "lucide-react";
import {
  CaptureUpdateAction,
  Excalidraw,
  reconcileElements,
  restoreElements,
} from "@excalidraw/excalidraw";
import type { OrderedExcalidrawElement } from "@excalidraw/excalidraw/element/types";
import type { BinaryFileData, ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import { bindExcalidraw, type ExcalidrawBinding } from "@misty/runtime/canvas";
import type { Awareness } from "y-protocols/awareness";
import type * as Y from "yjs";
import { ErrorState, IconButton, PaneLoading, SidePanel, Text, notify } from "@misty-ui/desktop";
import { useAuth } from "@/features/account";
import { useArtifactReviewDraft } from "@/features/spaces/artifacts/ArtifactReviewActions";
import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";
import {
  ArtifactCommentsDrawer,
  ArtifactCommentsTrigger,
  CanvasCommentOverlay,
  useArtifactComments,
  type ArtifactCommentAnchor,
  type ArtifactCommentThread,
} from "@/features/spaces/comments";
import { RoomFrame, roomTitle, useRoomPanel, type RoomSide } from "@/features/spaces/rooms/RoomBar";
import type { JsonRoom } from "@/features/spaces/rooms/jsonRoom";
import { useRoomPresence } from "@/features/spaces/rooms/roomPresence";
import { useJsonRoom } from "@/features/spaces/rooms/useJsonRoom";
import { ELEMENTS_MAP, FILES_MAP, whiteboardCodec } from "./whiteboardCodec";
import {
  WhiteboardFlowPlayerBar,
  WhiteboardFlowsDrawer,
  focusCanvasStep,
  useCanvasFlows,
} from "./WhiteboardFlowsDrawer";

const LOCAL_ORIGIN = Symbol("whiteboard-local");

function useMistyTheme(): "dark" | "light" {
  const read = (): "dark" | "light" =>
    typeof document !== "undefined" &&
    document.documentElement.getAttribute("data-theme") === "light"
      ? "light"
      : "dark";
  const [theme, setTheme] = useState<"dark" | "light">(read);
  useEffect(() => {
    const observer = new MutationObserver(() => setTheme(read()));
    observer.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-theme"],
    });
    return () => observer.disconnect();
  }, []);
  return theme;
}

export function WhiteboardPage({
  artifact,
  onRename,
}: {
  artifact: Artifact;
  onRename(name: string): Promise<void>;
}) {
  const opened = useJsonRoom(artifact, "whiteboard", whiteboardCodec);
  if (opened.state === "loading") {
    return <PaneLoading label="Opening the whiteboard" what="the whiteboard" />;
  }
  if (opened.state === "failed") {
    return (
      <ErrorState
        title={`${roomTitle(artifact.name)} couldn't open`}
        line={opened.error}
        action={{ label: "Try again", onClick: opened.retry }}
      />
    );
  }
  return (
    <WhiteboardRoom
      artifact={artifact}
      doc={opened.doc}
      awareness={opened.awareness}
      room={opened.room}
      editable={opened.editable}
      onRename={onRename}
    />
  );
}

function WhiteboardRoom({
  artifact,
  doc,
  awareness,
  room,
  editable,
  onRename,
}: {
  artifact: Artifact;
  doc: Y.Doc;
  awareness: Awareness | null;
  room: JsonRoom | null;
  editable: boolean;
  onRename(name: string): Promise<void>;
}) {
  const { user } = useAuth();
  const theme = useMistyTheme();
  const people = useRoomPresence(awareness, user?.id);
  const [panel, setPanel] = useRoomPanel();
  const [flowsOpen, setFlowsOpen] = useState(false);
  const [activeFlow, setActiveFlow] = useState<{ flowId: string; stepIndex: number } | null>(null);
  const [pinMode, setPinMode] = useState(false);
  const [selectedThreadId, setSelectedThreadId] = useState<string | null>(null);
  const [pendingAnchor, setPendingAnchor] = useState<ArtifactCommentAnchor | null>(null);
  const { threads, openCount } = useArtifactComments(artifact.space_id, artifact.id);
  const { flows } = useCanvasFlows(doc);
  const [api, setAPI] = useState<ExcalidrawImperativeAPI | null>(null);
  const bindingRef = useRef<ExcalidrawBinding<OrderedExcalidrawElement, BinaryFileData> | null>(
    null,
  );
  const localVersionsRef = useRef(new Map<string, number>());

  const readCanvasSelection = useCallback(() => {
    if (!api) return { excerpt: "", selectionOnly: false };
    const selectedIds = Object.keys(api.getAppState().selectedElementIds ?? {}).filter(
      (id) => api.getAppState().selectedElementIds?.[id],
    );
    const all = api.getSceneElements().filter((el) => !el.isDeleted);
    const chosen = selectedIds.length
      ? all.filter((el) => selectedIds.includes(el.id))
      : all.slice(0, 30);
    const summary = chosen
      .map((el) => {
        const text =
          ("text" in el && typeof el.text === "string" && el.text.trim()) ||
          ("name" in el && typeof el.name === "string" && el.name.trim()) ||
          "";
        return `- [${el.type}] id=${el.id} at (${Math.round(el.x)}, ${Math.round(el.y)}) ${Math.round(el.width)}x${Math.round(el.height)}${text ? `: "${text}"` : ""}`;
      })
      .join("\n");
    return {
      excerpt: summary
        ? `Canvas artifact ${artifact.id} (${roomTitle(artifact.name)}):\n${summary}`
        : `Canvas artifact ${artifact.id} (${roomTitle(artifact.name)})`,
      selectionOnly: selectedIds.length > 0,
    };
  }, [api, artifact.id, artifact.name]);

  const artifactDraft = useArtifactReviewDraft({
    artifact,
    title: roomTitle(artifact.name),
    kind: "whiteboard",
    readPassage: readCanvasSelection,
  });

  const playFlow = useCallback(
    (flowId: string, stepIndex = 0) => {
      const flow = flows.find((item) => item.id === flowId);
      const step = flow?.steps[stepIndex];
      if (!flow || !step) return;
      setActiveFlow({ flowId, stepIndex });
      if (!focusCanvasStep(api, step.elementId)) {
        notify({ message: "That step's element is no longer on the canvas.", tone: "error" });
      }
    },
    [api, flows],
  );

  const playingFlow = activeFlow ? (flows.find((f) => f.id === activeFlow.flowId) ?? null) : null;

  const resolveCanvasElement = useCallback((): { elementId?: string; label?: string } | null => {
    if (!api) return null;
    const selectedIds = Object.keys(api.getAppState().selectedElementIds ?? {}).filter(
      (id) => api.getAppState().selectedElementIds?.[id],
    );
    const firstId = selectedIds[0];
    if (!firstId) return null;
    const found = api.getSceneElements().find((el) => el.id === firstId);
    if (!found) return { elementId: firstId };
    const text = "text" in found && typeof found.text === "string" ? found.text.trim() : "";
    return {
      elementId: found.id,
      label: text ? text.slice(0, 48) : found.type,
    };
  }, [api]);

  const handleSelectThread = useCallback(
    (thread: ArtifactCommentThread | null) => {
      setSelectedThreadId(thread?.id ?? null);
      if (thread) setPanel("comments");
    },
    [setPanel],
  );

  const handleCreatePin = useCallback(
    (anchor: ArtifactCommentAnchor) => {
      setPendingAnchor(anchor);
      setPinMode(false);
      setPanel("comments");
    },
    [setPanel],
  );

  useEffect(() => {
    if (panel) setFlowsOpen(false);
  }, [panel]);

  const side: RoomSide | null =
    panel === "comments"
      ? {
          id: "comments",
          name: "Comments",
          icon: MessageSquare,
          content: (
            <ArtifactCommentsDrawer
              spaceId={artifact.space_id}
              artifactId={artifact.id}
              artifactTitle={roomTitle(artifact.name)}
              artifactType="whiteboard"
              pendingAnchor={pendingAnchor}
              onClearPendingAnchor={() => setPendingAnchor(null)}
              selectedThreadId={selectedThreadId}
              onSelectThread={handleSelectThread}
              pinMode={pinMode}
              onTogglePinMode={() => setPinMode((prev) => !prev)}
            />
          ),
        }
      : null;

  useEffect(() => {
    if (!api) return;
    let framed = false;
    const frame = () => {
      if (framed || !api.getSceneElements().length) return;
      framed = true;
      api.scrollToContent(undefined, { fitToContent: true });
    };

    if (room) {
      const binding = bindExcalidraw(
        room.room as unknown as Parameters<typeof bindExcalidraw>[0],
        { api, excalidraw: { CaptureUpdateAction, reconcileElements, restoreElements } },
        { onRemote: frame },
      );
      bindingRef.current = binding;
      frame();
      return () => {
        bindingRef.current = null;
        binding.destroy();
      };
    }

    // Offline / local copy sync against Y.Doc
    const elementsMap = doc.getMap<OrderedExcalidrawElement>(ELEMENTS_MAP);
    const filesMap = doc.getMap<BinaryFileData>(FILES_MAP);
    const versions = localVersionsRef.current;
    versions.clear();

    const applyFromDoc = () => {
      const stored = [...elementsMap.values()];
      for (const el of stored) versions.set(el.id, el.version);
      const files = [...filesMap.values()];
      if (files.length) api.addFiles(files);
      const restored = restoreElements(stored, null);
      api.updateScene({ elements: restored, captureUpdate: CaptureUpdateAction.NEVER });
      frame();
    };

    const onDocUpdate = (_update: Uint8Array, origin: unknown) => {
      if (origin === LOCAL_ORIGIN) return;
      applyFromDoc();
    };

    applyFromDoc();
    doc.on("update", onDocUpdate);
    return () => {
      doc.off("update", onDocUpdate);
    };
  }, [api, doc, room]);

  return (
    <RoomFrame
      spaceId={artifact.space_id}
      name={artifact.name}
      item={artifact}
      onRename={editable ? onRename : undefined}
      people={people}
      side={side}
      onCloseSide={() => {
        setFlowsOpen(false);
        setPanel(null);
      }}
      tools={
        <>
          {artifactDraft.tools}
          <IconButton
            label={flowsOpen ? "Hide canvas flows" : "Play-through flows"}
            aria-pressed={flowsOpen}
            onClick={() => {
              const next = !flowsOpen;
              setFlowsOpen(next);
              if (next) setPanel(null);
            }}
          >
            <Play className={flowsOpen || playingFlow ? "text-tone-blue" : undefined} />
          </IconButton>
          <IconButton
            label={pinMode ? "Exit pin comment mode" : "Pin a comment on canvas"}
            aria-pressed={pinMode}
            onClick={() => setPinMode((prev) => !prev)}
          >
            <MapPin className={pinMode ? "text-tone-blue" : undefined} />
          </IconButton>
          <ArtifactCommentsTrigger
            openCount={openCount}
            pressed={panel === "comments" && !flowsOpen}
            onClick={() => {
              setFlowsOpen(false);
              setPanel(panel === "comments" ? null : "comments");
            }}
          />
        </>
      }
    >
      <div className="flex size-full min-h-0 overflow-hidden">
        <div className="relative min-h-0 min-w-0 flex-1 overflow-hidden">
          <Excalidraw
            excalidrawAPI={setAPI}
            theme={theme}
            viewModeEnabled={!editable}
            isCollaborating={Boolean(room)}
            onChange={(elements, appState, files) => {
              if (bindingRef.current) {
                bindingRef.current.local(
                  elements as readonly OrderedExcalidrawElement[],
                  appState,
                  files as Readonly<Record<string, BinaryFileData>>,
                );
                return;
              }
              if (!editable) return;
              const elementsMap = doc.getMap<OrderedExcalidrawElement>(ELEMENTS_MAP);
              const filesMap = doc.getMap<BinaryFileData>(FILES_MAP);
              const versions = localVersionsRef.current;
              const changed: OrderedExcalidrawElement[] = [];
              for (const el of elements as readonly OrderedExcalidrawElement[]) {
                if (versions.get(el.id) !== el.version) {
                  versions.set(el.id, el.version);
                  changed.push(el);
                }
              }
              const newFiles = Object.values(files).filter((f) => !filesMap.has(f.id));
              if (!changed.length && !newFiles.length) return;
              doc.transact(() => {
                for (const el of changed) elementsMap.set(el.id, el);
                for (const file of newFiles) filesMap.set(file.id, file);
              }, LOCAL_ORIGIN);
            }}
            onPointerUpdate={({ pointer, button }) => bindingRef.current?.pointer(pointer, button)}
            UIOptions={{
              canvasActions: {
                loadScene: false,
                saveToActiveFile: false,
                toggleTheme: false,
              },
            }}
          />
          <CanvasCommentOverlay
            mode="canvas"
            threads={threads}
            pinMode={pinMode}
            onPinModeChange={setPinMode}
            selectedThreadId={selectedThreadId}
            onSelectThread={(thread) => handleSelectThread(thread)}
            onCreatePin={handleCreatePin}
            pendingAnchor={pendingAnchor}
            resolveElementAt={resolveCanvasElement}
          />
          {playingFlow && activeFlow ? (
            <WhiteboardFlowPlayerBar
              flow={playingFlow}
              stepIndex={activeFlow.stepIndex}
              onStep={(next) => playFlow(playingFlow.id, next)}
              onStop={() => setActiveFlow(null)}
            />
          ) : null}
          <div className="pointer-events-none absolute right-3 bottom-2">
            <Text size="micro" tone="muted">
              Powered by Excalidraw
            </Text>
          </div>
        </div>
        {flowsOpen ? (
          <div className="h-full w-80 shrink-0 border-l">
            <SidePanel
              label={`Flows of ${roomTitle(artifact.name)}`}
              name="Flows"
              icon={Play}
              onClose={() => setFlowsOpen(false)}
            >
              <WhiteboardFlowsDrawer
                doc={doc}
                api={api}
                editable={editable}
                activeFlowId={activeFlow?.flowId ?? null}
                activeStepIndex={activeFlow?.stepIndex ?? 0}
                onPlay={playFlow}
                onStop={() => setActiveFlow(null)}
              />
            </SidePanel>
          </div>
        ) : null}
      </div>
      {artifactDraft.dialog}
    </RoomFrame>
  );
}
