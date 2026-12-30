import { useEffect, useMemo, useState } from "react";
import { FileNameIcon } from "@/features/file-access";
import {
  buildThreadPath,
  buildThreadRouteId,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { sharedRouteOf } from "@/desktop/shell/DesktopLayout/build-page/shared/shared_route";
import { useFileTarget } from "@/desktop/shell/DesktopLayout/build-page/workspaces/files/workspace_file_target";
import {
  indexWorkspaceFiles,
  workspaceMatches,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/files/workspace_files";
import { scoped, type QuickOpenSource } from "./quick_open";
import type { SearchHit } from "./search_types";

function matchesRegisteredRoute(route: string, targetId: string): boolean {
  const baseRoute = route.split("#", 1)[0] ?? route;
  if (baseRoute === buildThreadPath(targetId) || buildThreadRouteId(baseRoute) === targetId)
    return true;
  const shared = sharedRouteOf(baseRoute);
  return Boolean(shared && `shared-${shared.workspaceId}` === targetId);
}

export function useWorkspaceFiles(input: QuickOpenSource | undefined, text: string) {
  const jump = scoped(input);
  const registered = useFileTarget((state) => state.source);
  const current = jump?.tabs.find((tab) => tab.id === jump.current && !tab.placeholder);
  const source =
    registered &&
    current &&
    registered.scope === jump?.scope &&
    registered.viewId === current.id &&
    matchesRegisteredRoute(current.route, registered.id) &&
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
