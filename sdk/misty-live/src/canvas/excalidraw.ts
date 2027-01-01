import type * as Y from "yjs";
import type { RoomClient } from "../room/roomClient";
import type { AvatarTone } from "../room/types";

interface ExcalidrawElementLike {
  id: string;
  version: number;
}

interface ExcalidrawFileLike {
  id: string;
}

interface ExcalidrawPointer {
  x: number;
  y: number;
  tool: "pointer" | "laser";
}

export interface ExcalidrawAPILike<
  Element extends ExcalidrawElementLike,
  File extends ExcalidrawFileLike,
> {
  getSceneElementsIncludingDeleted(): readonly Element[];
  getAppState(): unknown;
  updateScene(scene: never): void;
  addFiles(files: File[]): void;
}

export interface ExcalidrawLibrary {
  restoreElements(elements: never, localElements: null): unknown;
  reconcileElements(local: never, remote: never, appState: never): unknown;
  CaptureUpdateAction: { NEVER: unknown };
}

export interface ExcalidrawBinding<
  Element extends ExcalidrawElementLike = ExcalidrawElementLike,
  File extends ExcalidrawFileLike = ExcalidrawFileLike,
> {
  readonly empty: boolean;
  local(
    elements: readonly Element[],
    appState: { selectedElementIds: Readonly<Record<string, boolean>> },
    files: Readonly<Record<string, File>>,
  ): void;
  pointer(pointer: ExcalidrawPointer, button: "up" | "down"): void;
  destroy(): void;
}

interface ExcalidrawOptions {
  onRemote?: () => void;
}

interface PeerState {
  pointer?: ExcalidrawPointer;
  button?: "up" | "down";
  selected?: Record<string, boolean>;
}

const TONE_COLORS: Record<AvatarTone, string> = {
  red: "#eab7ab",
  orange: "#f0c38e",
  yellow: "#f0d58c",
  green: "#c5cf8e",
  blue: "#a0c4d4",
  purple: "#d3b3c9",
  gray: "#d5c9b8",
};
const TONE_INK = "#3c3836";

const LOCAL = Symbol("misty-excalidraw");
const POINTER_MS = 40;

function sameKeys(
  a: Record<string, unknown> | undefined,
  b: Record<string, unknown> | undefined,
): boolean {
  const left = Object.keys(a ?? {});
  const right = Object.keys(b ?? {});
  return left.length === right.length && left.every((key) => !!b && key in b);
}

export function bindExcalidraw<
  Element extends ExcalidrawElementLike,
  File extends ExcalidrawFileLike,
>(
  room: Pick<RoomClient, "doc" | "awareness" | "identity">,
  parts: { api: ExcalidrawAPILike<Element, File>; excalidraw: ExcalidrawLibrary },
  options: ExcalidrawOptions = {},
): ExcalidrawBinding<Element, File> {
  const { api, excalidraw } = parts;
  const doc = room.doc;
  const awareness = room.awareness;
  const elements = doc.getMap<Element>("elements");
  const files = doc.getMap<File>("files");
  const versions = new Map<string, number>();
  let pointerTimer: ReturnType<typeof setTimeout> | undefined;
  let pendingPointer: ExcalidrawPointer | undefined;
  let destroyed = false;

  const apply = (remote: Element[]) => {
    if (!remote.length) return;
    for (const element of remote)
      versions.set(element.id, Math.max(versions.get(element.id) ?? -1, element.version));
    const restored = excalidraw.restoreElements(remote as never, null);
    const merged = excalidraw.reconcileElements(
      api.getSceneElementsIncludingDeleted() as never,
      restored as never,
      api.getAppState() as never,
    );
    api.updateScene({
      elements: merged,
      captureUpdate: excalidraw.CaptureUpdateAction.NEVER,
    } as never);
  };

  const addFiles = (added: File[]) => {
    if (added.length) api.addFiles(added);
  };

  const remoteElements = (event: Y.YMapEvent<Element>, transaction: Y.Transaction) => {
    if (transaction.origin === LOCAL || destroyed) return;
    apply(
      [...event.keysChanged]
        .map((id) => elements.get(id))
        .filter((element): element is Element => !!element),
    );
    options.onRemote?.();
  };

  const remoteFiles = (event: Y.YMapEvent<File>, transaction: Y.Transaction) => {
    if (transaction.origin === LOCAL || destroyed) return;
    addFiles(
      [...event.keysChanged].map((id) => files.get(id)).filter((file): file is File => !!file),
    );
  };

  const peers = (change?: { added: number[]; updated: number[]; removed: number[] }) => {
    if (destroyed) return;
    const touched = change ? [...change.added, ...change.updated, ...change.removed] : [];
    if (touched.length && touched.every((client) => client === doc.clientID)) return;
    const collaborators = new Map<string, unknown>();
    for (const [client, raw] of awareness.getStates()) {
      if (client === doc.clientID) continue;
      const outer = (raw ?? {}) as PeerState & { presence?: PeerState | null };
      const state: PeerState = outer.presence ? { ...outer, ...outer.presence } : outer;
      const who = room.identity(client);
      collaborators.set(String(client), {
        id: who?.user_id ?? String(client),
        username: who?.name ?? null,
        color: { background: TONE_COLORS[who?.tone ?? "gray"], stroke: TONE_INK },
        pointer: state.pointer,
        button: state.button,
        selectedElementIds: state.selected,
      });
    }
    api.updateScene({ collaborators } as never);
  };

  awareness.setLocalState({} satisfies PeerState);
  elements.observe(remoteElements);
  files.observe(remoteFiles);
  awareness.on("change", peers);
  apply([...elements.values()]);
  addFiles([...files.values()]);
  peers();

  return {
    get empty() {
      return elements.size === 0;
    },
    local(next, appState, nextFiles) {
      if (destroyed) return;
      const changed = next.filter((element) => (versions.get(element.id) ?? -1) < element.version);
      const added = Object.values(nextFiles).filter((file) => !files.has(file.id));
      if (changed.length || added.length) {
        doc.transact(() => {
          for (const element of changed) {
            versions.set(element.id, element.version);
            const stored = elements.get(element.id);
            if (stored && stored.version >= element.version) continue;
            elements.set(element.id, element);
          }
          for (const file of added) files.set(file.id, file);
        }, LOCAL);
      }
      const selected = appState.selectedElementIds;
      const mine = awareness.getLocalState() as PeerState | null;
      if (!sameKeys(mine?.selected, selected))
        awareness.setLocalStateField("selected", { ...selected });
    },
    pointer(pointer, button) {
      if (destroyed) return;
      pendingPointer = pointer;
      if ((awareness.getLocalState() as PeerState | null)?.button !== button)
        awareness.setLocalStateField("button", button);
      if (pointerTimer) return;
      pointerTimer = setTimeout(() => {
        pointerTimer = undefined;
        if (!destroyed) awareness.setLocalStateField("pointer", pendingPointer);
      }, POINTER_MS);
    },
    destroy() {
      destroyed = true;
      clearTimeout(pointerTimer);
      elements.unobserve(remoteElements);
      files.unobserve(remoteFiles);
      awareness.off("change", peers);
    },
  };
}
