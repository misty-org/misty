import { remapOpenEditorTabs, type Retarget } from "./editor_path_move";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  EditorNavigationHistory,
  locationOf,
  withCursor,
  type Direction,
} from "./editor_navigation";
import {
  initialTabs,
  openFile,
  type EditorTarget,
  type EditorTabs,
  type createEditorMemory,
} from "./editor_tabs";

export function useWorkspaceTabs(
  ownerKey: string,
  memory: ReturnType<typeof createEditorMemory> | undefined,
  pending: readonly string[],
  target?: EditorTarget,
) {
  const load = () => {
    const snapshot = memory?.read(ownerKey);
    return {
      memory,
      ownerKey,
      snapshot,
      history: snapshot?.navigation ?? new EditorNavigationHistory(),
    };
  };
  const [loaded, setLoaded] = useState(load);
  const { snapshot, history } = loaded;
  const [tabs, commit] = useState(() => initialTabs(pending, snapshot?.tabs, target));
  // Saved tabs can arrive after the page. Take them before anything remembers the empty ones.
  if (loaded.memory !== memory || loaded.ownerKey !== ownerKey) {
    const next = load();
    setLoaded(next);
    commit(initialTabs(pending, next.snapshot?.tabs, target));
  }
  const [available, setAvailable] = useState(0);
  const [jump, setJump] = useState(0);
  const active = tabs.files.find((file) => file.relative === tabs.active);
  const current = useRef(tabs);
  const path = active?.relative,
    line = active?.line,
    column = active?.column,
    preview = active?.preview;
  useLayoutEffect(() => {
    current.current = tabs;
    memory?.remember(ownerKey, { tabs, navigation: history });
  }, [memory, ownerKey, tabs, history]);
  useLayoutEffect(() => {
    if (path) history.record(locationOf({ relative: path, line, column, preview }), true);
    setAvailable(history.available);
  }, [history, path, line, column, preview, jump]);
  // Keep the last settled cursor across restart without saving on every
  // selection event or reselecting a tab while the person is typing.
  const pendingCursor = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const flushCursor = useCallback(() => {
    clearTimeout(pendingCursor.current);
    const latest = withCursor(current.current, history.current);
    if (latest !== current.current) memory?.remember(ownerKey, { tabs: latest });
  }, [ownerKey, memory, history]);
  useLayoutEffect(() => flushCursor, [flushCursor]);
  const setTabs = useCallback(
    (change: (previous: EditorTabs) => EditorTabs) => {
      const position = history.current;
      commit((previous) => {
        const next = change(previous);
        if (
          previous.active === next.active &&
          !!next.files.find((tab) => tab.relative === next.active)?.preview === !!position?.preview
        )
          return next;
        return change(withCursor(previous, position));
      });
    },
    [history],
  );

  const retarget = useCallback<Retarget>(
    (moves, remapped) => {
      const cursor = history.current && { ...history.current };
      clearTimeout(pendingCursor.current);
      if (!remapped?.has(history)) {
        history.remap(moves);
        remapped?.add(history);
      }
      setAvailable(history.available);
      commit((previous) => remapOpenEditorTabs(withCursor(previous, cursor), moves));
    },
    [history],
  );
  const open = useCallback(
    (next: EditorTarget) => {
      setTabs((previous) => openFile(previous, next));
      if (next.line) setJump((value) => value + 1);
    },
    [setTabs],
  );
  const previousTarget = useRef(target);
  useEffect(() => {
    if (target && target !== previousTarget.current) open(target);
    previousTarget.current = target;
  }, [target, open]);

  const navigate = useCallback(
    (direction: Direction) => {
      const position = history.current;
      const next = history.step(direction);
      if (!next) return false;
      commit((previous) => openFile(withCursor(previous, position), next));
      setJump((value) => value + 1);
      setAvailable(history.available);
      return true;
    },
    [history],
  );
  const onCursor = useCallback(
    (line: number, column: number, source?: "jump" | "restore") => {
      if (!path || preview || current.current.active !== path) return;
      const point = { relative: path, line, column, preview: false };
      if (source === "restore") return history.restored(point);
      const previous = history.available;
      history.record(point, source === "jump");
      clearTimeout(pendingCursor.current);
      if (memory) pendingCursor.current = setTimeout(flushCursor, 1000);
      if (history.available !== previous) setAvailable(history.available);
    },
    [path, preview, history, memory, flushCursor],
  );
  const navigation = useMemo(() => ({ jump, navigate, onCursor }), [jump, navigate, onCursor]);
  return {
    tabs,
    active,
    setTabs,
    retarget,
    open,
    navigation,
    canBack: !!(available & 1),
    canForward: !!(available & 2),
    explorerWidth: snapshot?.explorerWidth ?? 28,
  };
}
