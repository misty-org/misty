import { useMemo } from "react";
import type { MarkRender } from "@misty/ui";
import { useInstalledApps } from "./use_installed_apps";
import { appEntry, catalogLogoUrl } from "./third_party_apps";

export interface LauncherApp {
  id: string;
  name: string;
  logo: string;
  render?: MarkRender;
  category: string;
}

export function useLauncherApps(): LauncherApp[] {
  const { apps } = useInstalledApps();
  return useMemo(
    () =>
      (apps ?? [])
        .map((app) => {
          const entry = appEntry(app);
          return {
            id: app.app_id,
            name: entry?.name ?? app.app_id,
            logo: entry ? catalogLogoUrl(entry) : "",
            render: entry?.icon_render,
            category: entry?.category ?? "general",
          };
        })
        .sort((a, b) => a.name.localeCompare(b.name)),
    [apps],
  );
}
