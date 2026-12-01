import { useMemo, useState } from "react";
import { create } from "zustand";
import { AddAppTile, AppLauncher, AppLauncherSection, AppLogoImage, AppTile } from "@misty/ui";
import { useRegistry } from "@/native/registry";
import { appRoute } from "./app_routes";
import { appEntry, catalogLogoUrl } from "./third_party_apps";
import { useInstalledApps } from "./use_installed_apps";

export const useAppLauncher = create<{ open: boolean; setOpen(open: boolean): void }>((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
}));

export function AppsLauncher(props: { spaceId: string; onOpen(route: string): void }) {
  const open = useAppLauncher((state) => state.open);
  const setOpen = useAppLauncher((state) => state.setOpen);
  const [query, setQuery] = useState("");
  const { apps } = useInstalledApps();
  const categories = useRegistry((state) => state.categories);
  const tiles = useMemo(() => {
    const added = (apps ?? []).map((app) => {
      const entry = appEntry(app);
      return {
        id: app.app_id,
        name: entry?.name ?? app.app_id,
        logo: entry ? catalogLogoUrl(entry) : "",
        render: entry?.icon_render,
        category: entry?.category ?? "general",
      };
    });
    const words = query.trim().toLocaleLowerCase();
    return added.filter((tile) => !words || tile.name.toLocaleLowerCase().includes(words));
  }, [apps, query]);
  const groups = useMemo(() => {
    if (!categories.length) return tiles.length ? [{ id: "apps", name: "", tiles }] : [];
    const known = new Set(categories.map((one) => one.id));
    const filed = tiles.map((tile) =>
      known.has(tile.category) ? tile : { ...tile, category: "general" },
    );
    return categories
      .map((one) => ({
        ...one,
        tiles: filed
          .filter((tile) => tile.category === one.id)
          .sort((a, b) => a.name.localeCompare(b.name)),
      }))
      .filter((one) => one.tiles.length);
  }, [categories, tiles]);
  const close = () => {
    setOpen(false);
    setQuery("");
  };
  const launch = (id: string) => {
    close();
    props.onOpen(appRoute(props.spaceId, id));
  };
  const canAdd = !query.trim();
  return (
    <AppLauncher
      open={open}
      onOpenChange={(next) => (next ? setOpen(true) : close())}
      query={query}
      onQueryChange={setQuery}
      onSubmit={() => {
        const first = groups[0]?.tiles[0];
        if (first) launch(first.id);
      }}
      empty={!tiles.length && !canAdd}
      grouped
    >
      {groups.map((group) => (
        <AppLauncherSection
          key={group.id}
          title={group.name || undefined}
          count={group.name ? group.tiles.length : undefined}
        >
          {group.tiles.map((tile) => (
            <AppTile
              key={tile.id}
              mark={
                <AppLogoImage
                  src={tile.logo || undefined}
                  name={tile.name}
                  size="launcher"
                  render={tile.render}
                />
              }
              label={tile.name}
              onClick={() => launch(tile.id)}
            />
          ))}
        </AppLauncherSection>
      ))}
      {canAdd ? (
        <AppLauncherSection>
          <AddAppTile
            onClick={() => {
              close();
              props.onOpen(`/spaces/${encodeURIComponent(props.spaceId)}/explore?tab=apps`);
            }}
          />
        </AppLauncherSection>
      ) : null}
    </AppLauncher>
  );
}
