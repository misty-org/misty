// What was read of a project last, for every page that shows it. It is read again when a page is opened, when its
// computer is back and when something changed there.
import type { ProjectAccessClient } from "@misty/work/project/project_access";
import { useFocusEffect } from "@react-navigation/native";
import { useCallback, useEffect, useMemo } from "react";
import { AppState } from "react-native";
import { create } from "zustand";
import { workspaceChanged } from "@/model/asked";
import { reasonOf } from "@/model/reason";
import { projectAt, useProjectOnline, workspacesAt } from "./projects";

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

/** Something changed in a project: what is on the screen is read again, and the rest is forgotten. */
export function projectChanged(project: string) {
  useReads.setState(
    (state) => Object.fromEntries(Object.entries(state).filter(([key]) => (JSON.parse(key) as [string])[0] !== project || onScreen.has(key))),
    true,
  );
  for (const [key, shown] of onScreen) if (shown.project === project) void read(key, project, shown.read);
  // Work's own pages show the same checkout.
  for (const workspace of workspacesAt(project)) workspaceChanged(workspace);
}

AppState.addEventListener("change", (state) => {
  if (state === "active") for (const [key, shown] of onScreen) void read(key, shown.project, shown.read);
});

export const forgetReads = () => useReads.setState({}, true);
