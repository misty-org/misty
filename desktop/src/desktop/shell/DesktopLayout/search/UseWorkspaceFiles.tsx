import { useEffect, useMemo, useState } from "react";
import { FileNameIcon } from "@/features/files";
import { workspacePathFrom } from "@/desktop/shell/DesktopLayout/workbench/workspaces/catalog";
import { useFileTarget } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/workspace_file_target";
import {
  indexWorkspaceFiles,
  workspaceMatches,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/workspace_files";
import { scoped, type QuickOpenSource } from "./quick_open";
import type { SearchHit } from "./search_types";

export function useWorkspaceFiles(input: QuickOpenSource | undefined, text: string) {
  const jump = scoped(input);
  const registered = useFileTarget((state) => state.source);
  const current = jump?.tabs.find((tab) => tab.id === jump.current && !tab.placeholder);
  const source =
    registered &&
    registered.scope === jump?.scope &&
    registered.viewId === current?.id &&
    current.route === workspacePathFrom(current.route, jump.spaceId, registered.id) &&
    JSON.parse(jump.scope)[0] === registered.account
      ? registered
      : undefined;
  const [index, setIndex] = useState<{ source: typeof registered; files: string[] }>();
  useEffect(() => {
    if (!source) {
      setIndex(undefined);
      return;
    }
    let live = true;
    void indexWorkspaceFiles(source).then(
      (files) => {
        if (live) setIndex({ source, files });
      },
      () => {
        if (live) setIndex({ source, files: [] });
      },
    );
    return () => {
      live = false;
    };
  }, [source]);
  const hits = useMemo<SearchHit[]>(() => {
    if (!source || !index || index.source !== source) return [];
    const recent = source.recent();
    return workspaceMatches(text, index.files, recent).map((target, position) => {
      const name = target.relative.split("/").pop()!;
      return {
        kind: "files",
        localOnly: true,
        id: "workspace-file:" + target.relative,
        group: recent.includes(target.relative) ? "Recent files" : "Workspace files",
        title: name,
        icon: <FileNameIcon name={name} />,
        match: 100 - position,
        excerpt: [{ text: target.relative, marked: false }],
        open: () => {
          if (useFileTarget.getState().source !== source)
            throw new Error("Reopen the workspace to view this file.");
          source.open(target);
        },
      };
    });
  }, [source, index, text]);
  return { hits, waiting: !!source && index?.source !== source };
}
