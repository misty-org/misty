import { useLayoutEffect, useRef, useState } from "react";
import { notify } from "@misty/ui";
import { pickPaths } from "@/shared/lib/file_pick";
import type { SpaceProject } from "@misty/work/tasks/task_types";
import { useProjectRepositoryStore } from "./project_repository_store";

type Clone = (url: string, parent: string) => Promise<string>;

// Remount the form and its child views on an owner change, even if the
// two users have a clone at exactly the same path on the same computer.
export function useRepositoryKey(spaceId: string, project?: SpaceProject) {
  const generation = useProjectRepositoryStore((state) => state.generation);
  return JSON.stringify([generation, spaceId, project?.id]);
}

export function useCheckoutPicker(project: SpaceProject, clone: Clone | undefined) {
  const [picking, setPicking] = useState(false);
  const live = useRef<symbol | null>(null);
  const setCheckout = useProjectRepositoryStore((state) => state.setCheckout);
  useLayoutEffect(() => {
    live.current = Symbol();
    setPicking(false);
    return () => {
      live.current = null;
    };
  }, [project.repository_url]);

  const pick = async (cloning: boolean) => {
    const remote = project.repository_url;
    const operation = live.current;
    if (!operation || picking || (cloning && (!remote || !clone))) return;
    const initial = useProjectRepositoryStore.getState().byProjectId[project.id];
    const current = () => {
      const state = useProjectRepositoryStore.getState();
      return (
        live.current === operation &&
        state.setCheckout === setCheckout &&
        state.byProjectId[project.id] === initial
      );
    };
    setPicking(true);
    try {
      const [picked] = await pickPaths({
        folders: true,
        title: cloning ? "Choose where to clone" : "Locate local checkout",
      });
      if (!picked || !current()) return;
      const path = cloning && clone && remote ? await clone(remote, picked) : picked;
      if (!current()) return;
      setCheckout(project.id, path);
      if (useProjectRepositoryStore.getState().byProjectId[project.id] !== path)
        throw new Error("Choose an absolute checkout folder.");
      notify({ message: cloning ? `Cloned to ${path}.` : "Linked local checkout on this device." });
    } catch (cause) {
      if (!current()) return;
      const detail =
        cause instanceof Error ? cause.message : typeof cause === "string" ? cause : "";
      notify({
        message:
          detail || (cloning ? "Couldn't clone that repository." : "Couldn't locate that folder."),
        tone: "error",
      });
    } finally {
      if (live.current === operation) setPicking(false);
    }
  };
  return { picking, cloneRepo: () => pick(true), locateFolder: () => pick(false) };
}
