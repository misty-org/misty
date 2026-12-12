import { useEffect, useMemo, useState } from "react";
import * as Y from "yjs";

export const LOCAL_EDIT = Symbol("local-edit");

export function useDocState<T>(doc: Y.Doc | null, read: (doc: Y.Doc) => T): T | null {
  const [value, setValue] = useState<T | null>(() => (doc ? read(doc) : null));
  useEffect(() => {
    if (!doc) {
      setValue(null);
      return;
    }
    const update = () => setValue(read(doc));
    update();
    doc.on("update", update);
    return () => doc.off("update", update);
  }, [doc, read]);
  return value;
}

export interface LocalUndo {
  undo(): void;
  redo(): void;
  canUndo: boolean;
  canRedo: boolean;
}

export function useLocalUndo(
  doc: Y.Doc | null,
  scope: (doc: Y.Doc) => Y.AbstractType<unknown>[],
): LocalUndo {
  const manager = useMemo(
    () =>
      doc
        ? new Y.UndoManager(scope(doc), {
            trackedOrigins: new Set([LOCAL_EDIT]),
            captureTimeout: 600,
          })
        : null,
    [doc, scope],
  );
  const [state, setState] = useState({ canUndo: false, canRedo: false });
  useEffect(() => {
    if (!manager) return;
    const update = () => setState({ canUndo: manager.canUndo(), canRedo: manager.canRedo() });
    manager.on("stack-item-added", update);
    manager.on("stack-item-popped", update);
    manager.on("stack-cleared", update);
    return () => {
      manager.off("stack-item-added", update);
      manager.off("stack-item-popped", update);
      manager.off("stack-cleared", update);
      manager.destroy();
    };
  }, [manager]);
  return {
    undo: () => manager?.undo(),
    redo: () => manager?.redo(),
    ...state,
  };
}
