import "@excalidraw/excalidraw/index.css";
import { useEffect, useRef, useState } from "react";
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
import { ErrorState, FramedPage, PaneLoading, Text } from "@misty/ui";
import { useAuth } from "@/features/account";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { OfficePresenceOverlay } from "@/features/spaces/rooms/OfficePresenceOverlay";
import { RoomBar, roomTitle } from "@/features/spaces/rooms/RoomBar";
import type { JsonRoom } from "@/features/spaces/rooms/json_room";
import { useRoomPresence } from "@/features/spaces/rooms/room_presence";
import { useJsonRoom } from "@/features/spaces/rooms/use_json_room";
import { ELEMENTS_MAP, FILES_MAP, whiteboardCodec } from "./whiteboard_codec";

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
    return (
      <FramedPage>
        <PaneLoading label="Opening the whiteboard" what="the whiteboard" />
      </FramedPage>
    );
  }
  if (opened.state === "failed") {
    return (
      <FramedPage>
        <ErrorState
          title={`${roomTitle(artifact.name)} couldn't open`}
          line={opened.error}
          action={{ label: "Try again", onClick: opened.retry }}
        />
      </FramedPage>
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
  const [api, setAPI] = useState<ExcalidrawImperativeAPI | null>(null);
  const bindingRef = useRef<ExcalidrawBinding<OrderedExcalidrawElement, BinaryFileData> | null>(
    null,
  );
  const localVersionsRef = useRef(new Map<string, number>());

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
    <FramedPage
      header={
        <RoomBar
          spaceId={artifact.space_id}
          name={artifact.name}
          onRename={editable ? onRename : undefined}
          people={people}
        />
      }
    >
      <div className="relative size-full min-h-0 overflow-hidden">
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
        <OfficePresenceOverlay spaceId={artifact.space_id} artifactId={artifact.id} peers={[]} />
        <div className="pointer-events-none absolute right-3 bottom-2">
          <Text size="micro" tone="muted">
            Powered by Excalidraw
          </Text>
        </div>
      </div>
    </FramedPage>
  );
}
