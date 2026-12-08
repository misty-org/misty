import { exploreApps } from "./explore_apps";

export const appProgress = (download: { received: number; total: number } | undefined) =>
  download
    ? {
        value: download.total
          ? download.received / download.total
          : download.received
            ? undefined
            : 0,
      }
    : undefined;

export function useDownloads(spaceId: string) {
  const apps = exploreApps().useExploreInstalledApps(spaceId);
  return { apps: apps.listed.filter((app) => apps.downloadOf(app.id)) };
}

export function useAppUpdates(spaceId: string) {
  const apps = exploreApps().useExploreInstalledApps(spaceId);
  const rows = apps.listed.flatMap((app) => {
    const from = apps.versionOf(app.id);
    return from !== undefined && from !== app.version ? [{ app, from }] : [];
  });
  return { apps, rows };
}

export function useInstalledCount(spaceId: string) {
  const downloads = useDownloads(spaceId);
  const updates = useAppUpdates(spaceId).rows.length;
  return downloads.apps.length + updates;
}
