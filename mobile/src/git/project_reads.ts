// What was read of a project last, for every page that shows it. It is read again when a page is opened, when its
// computer is back and when something changed there.
import type { ProjectAccessClient } from "@misty/work/project/project_access";
import { useFocusEffect } from "@react-navigation/native";
import { useCallback, useEffect, useMemo, useRef } from "react";
import { AppState } from "react-native";
import { create } from "zustand";
import { onAgentStep, useProjectOnline } from "@/editor/documents";
import { projectAt, workspacesAt } from "@/editor/projects";
import { workspaceChanged } from "@/model/asked";
import { reasonOf } from "@/model/reason";

type Entry = { answer?: unknown; problem?: string; loading: boolean };
type Read = (access: ProjectAccessClient) => Promise<unknown>;

const useReads = create<Record<string, Entry>>(() => ({}));
const onScreen = new Map<string, { project: string; read: Read; pages: number }>();
const latest = new Map<string, symbol>();

async function read(key: string, project: string, what: Read) {
  const mine = Symbol();
  latest.set(key, mine);
  const put = (entry: Entry) => {
    if (latest.get(key) === mine) useReads.setState((state) => ({ [key]: { ...state[key], ...entry } }));
  };
  put({ loading: true });
  try {
    put({ answer: await what(projectAt(project)), problem: undefined, loading: false });
  } catch (error) {
    put({ problem: reasonOf(error), loading: false });
  }
}

/** Reads something of a project to show. `name` says what, with everything it depends on. */
export function useProjectRead<Answer>(project: string, name: string | undefined, what: (access: ProjectAccessClient) => Promise<Answer>) {
  const key = name === undefined ? "" : JSON.stringify([project, name]);
  const entry = useReads((state) => state[key]);
  const online = useProjectOnline(project);
  // The name stands for what it reads, so a new function with the same name changes nothing.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const asks = useMemo(() => what, [key]);
  const reload = useCallback(() => (key ? read(key, project, asks) : Promise.resolve()), [asks, key, project]);
  useEffect(() => {
    if (!key) return;
    const shown = onScreen.get(key) ?? { project, read: asks, pages: 0 };
    shown.pages += 1;
    onScreen.set(key, shown);
    return () => {
      shown.pages -= 1;
      if (!shown.pages) onScreen.delete(key);
    };
  }, [asks, key, project]);
  // `online` is here to read it again once its computer is back.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useFocusEffect(useCallback(() => void reload(), [online, reload]));
  return { answer: entry?.answer as Answer | undefined, problem: entry?.problem, loading: Boolean(key) && (!entry || entry.loading), reload };
}

/** Reads one thing for each of several items, such as the folders that are open in a tree. */
export function useProjectReads<Answer>(project: string, name: string, items: readonly string[], what: (access: ProjectAccessClient, item: string) => Promise<Answer>) {
  const online = useProjectOnline(project);
  const entries = useReads();
  const ask = useRef(what);
  useEffect(() => void (ask.current = what));
  const keyOf = (item: string) => JSON.stringify([project, name, item]);
  const list = JSON.stringify(items);
  useEffect(() => {
    const keys = (JSON.parse(list) as string[]).map((item) => {
      const key = JSON.stringify([project, name, item]);
      const shown = onScreen.get(key) ?? { project, read: (access: ProjectAccessClient) => ask.current(access, item), pages: 0 };
      shown.pages += 1;
      onScreen.set(key, shown);
      if (!useReads.getState()[key]) void read(key, project, shown.read);
      return key;
    });
    return () => {
      for (const key of keys) {
        const shown = onScreen.get(key);
        if (!shown) continue;
        shown.pages -= 1;
        if (!shown.pages) onScreen.delete(key);
      }
    };
  }, [list, name, project]);
  const reload = useCallback(async () => {
    await Promise.all((JSON.parse(list) as string[]).map((item) => read(JSON.stringify([project, name, item]), project, (access) => ask.current(access, item))));
  }, [list, name, project]);
  // `online` is here to read them again once their computer is back.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useFocusEffect(useCallback(() => void reload(), [online, project]));
  return {
    of: (item: string) => {
      const entry = entries[keyOf(item)];
      return { answer: entry?.answer as Answer | undefined, problem: entry?.problem };
    },
    reload,
  };
}

const waiting = new Map<string, ReturnType<typeof setTimeout>>();

/** Something changed in a project: what is on the screen is read again, and the rest is forgotten. */
export function projectChanged(project: string) {
  clearTimeout(waiting.get(project));
  waiting.delete(project);
  useReads.setState(
    (state) => Object.fromEntries(Object.entries(state).filter(([key]) => (JSON.parse(key) as [string])[0] !== project || onScreen.has(key))),
    true,
  );
  for (const [key, shown] of onScreen) if (shown.project === project) void read(key, project, shown.read);
  // Work's own pages show the same checkout.
  for (const workspace of workspacesAt(project)) workspaceChanged(workspace);
}

/** An agent is at work there. Its steps come quickly, so they are taken together. */
export function projectChanges(project: string) {
  if (!waiting.has(project)) waiting.set(project, setTimeout(() => projectChanged(project), 1500));
}

AppState.addEventListener("change", (state) => {
  if (state === "active") for (const [key, shown] of onScreen) void read(key, shown.project, shown.read);
});

export const forgetReads = () => useReads.setState({}, true);

onAgentStep(projectChanges);
