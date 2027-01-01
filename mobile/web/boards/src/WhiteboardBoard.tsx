import "@excalidraw/excalidraw/index.css";
import { CaptureUpdateAction, Excalidraw, MainMenu, reconcileElements, restoreElements } from "@excalidraw/excalidraw";
import type { OrderedExcalidrawElement } from "@excalidraw/excalidraw/element/types";
import type { BinaryFileData, ExcalidrawImperativeAPI, ExcalidrawInitialDataState } from "@excalidraw/excalidraw/types";
import { bindExcalidraw, type ExcalidrawBinding } from "@misty/agent-kit/canvas";
import { useEffect, useMemo, useRef, useState } from "react";
import * as Y from "yjs";
import {
  ELEMENTS_MAP,
  FILES_MAP,
  loadWhiteboard,
  saveWhiteboard,
  type StoredElement,
  type StoredFile,
} from "@/features/spaces/whiteboard/whiteboardCodec";
import { makeSaver, tell, type Board, type Opening } from "./bridge";
import type { LiveBoard } from "./live";

function useDark() {
  const read = () => document.documentElement.dataset.theme === "dark";
  const [dark, setDark] = useState(read);
  useEffect(() => {
    const observer = new MutationObserver(() => setDark(read()));
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    return () => observer.disconnect();
  }, []);
  return dark;
}

export function WhiteboardBoard({ opening, live, onBoard }: { opening: Opening; live: LiveBoard | null; onBoard: (board: Board) => void }) {
  const dark = useDark();
  const [api, setApi] = useState<ExcalidrawImperativeAPI | null>(null);
  const binding = useRef<ExcalidrawBinding<OrderedExcalidrawElement, BinaryFileData>>(null);
  const doc = useMemo(() => {
    if (live) return live.room.doc;
    const made = new Y.Doc();
    loadWhiteboard(made, opening.text);
    return made;
  }, [live, opening]);
  const elements = doc.getMap<StoredElement>(ELEMENTS_MAP);
  const files = doc.getMap<StoredFile>(FILES_MAP);
  const versions = useRef(new Map<string, unknown>());
  const saver = useMemo(() => makeSaver(() => saveWhiteboard(doc)), [doc]);
  const start = useMemo<ExcalidrawInitialDataState>(() => {
    const kept = restoreElements([...elements.values()] as never, null);
    for (const element of kept) versions.current.set(element.id, element.version);
    return {
      elements: kept,
      files: Object.fromEntries([...files.values()].map((file) => [file.id, file as unknown as BinaryFileData])),
      scrollToContent: true,
    };
  }, [elements, files]);

  useEffect(() => {
    saver.start();
    window.addEventListener("pagehide", saver.flush);
    return () => window.removeEventListener("pagehide", saver.flush);
  }, [saver]);
  useEffect(() => {
    if (!api || !live) return;
    const bound = bindExcalidraw<OrderedExcalidrawElement, BinaryFileData>(live.room as unknown as Parameters<typeof bindExcalidraw>[0], {
      api,
      excalidraw: { CaptureUpdateAction, reconcileElements, restoreElements },
    });
    binding.current = bound;
    // Only what is drawn here is saved here. What others draw is theirs to save.
    const changed = (_update: Uint8Array, from: unknown) => void (opening.editable && !live.isTheirs(from) && saver.changed());
    doc.on("update", changed);
    return () => {
      doc.off("update", changed);
      binding.current = null;
      bound.destroy();
    };
  }, [api, doc, live, opening.editable, saver]);
  useEffect(() => {
    if (!api) return;
    onBoard({ send: saver.flush });
    // It is shown once the drawing is in and fits the phone.
    let frame = requestAnimationFrame(function look() {
      if (api.getAppState().isLoading) return void (frame = requestAnimationFrame(look));
      if (api.getSceneElements().length) api.scrollToContent(undefined, { fitToViewport: true, viewportZoomFactor: 0.85 });
      tell({ type: "opened" });
    });
    return () => cancelAnimationFrame(frame);
  }, [api, onBoard, saver]);

  return (
    <div className="whiteboard">
      <Excalidraw
        excalidrawAPI={setApi}
        initialData={start}
        theme={dark ? "dark" : "light"}
        viewModeEnabled={!opening.editable}
        isCollaborating={Boolean(live)}
        onPointerUpdate={({ pointer, button }) => binding.current?.pointer(pointer, button)}
        onLinkOpen={(element, event) => {
          event.preventDefault();
          if (element.link) tell({ type: "link", url: element.link });
        }}
        onChange={(now, state, held) => {
          if (live) return void (opening.editable && binding.current?.local(now, state, held));
          if (!opening.editable) return;
          const changed = now.filter((element) => versions.current.get(element.id) !== element.version);
          const added = Object.values(held).filter((file) => !files.has(file.id));
          if (!changed.length && !added.length) return;
          doc.transact(() => {
            for (const element of changed) {
              versions.current.set(element.id, element.version);
              elements.set(element.id, element as unknown as StoredElement);
            }
            for (const file of added) files.set(file.id, file as unknown as StoredFile);
          });
          saver.changed();
        }}
        UIOptions={{ canvasActions: { loadScene: false, saveToActiveFile: false, toggleTheme: false, export: false, saveAsImage: false } }}
      >
        <MainMenu>
          <MainMenu.DefaultItems.SearchMenu />
          {opening.editable ? <MainMenu.DefaultItems.ClearCanvas /> : null}
        </MainMenu>
      </Excalidraw>
    </div>
  );
}
