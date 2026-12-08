import type { ExploreCatalogApp, ExploreInstalledApps } from "./explore_apps";

export const asksMore = (apps: ExploreInstalledApps, app: ExploreCatalogApp) =>
  app.permissions.some((permission) => !apps.approvedOf(app.id).includes(permission));

export const updateAppNow = (apps: ExploreInstalledApps, app: ExploreCatalogApp) =>
  apps.install(app.id, app.version, app.permissions);
