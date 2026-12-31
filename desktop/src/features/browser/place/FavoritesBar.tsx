import { Pencil, StarOff } from "lucide-react";
import { useState } from "react";
import { BrowserFavoritesBar, IconButton, MenuItem, RenameItemDialog } from "@misty-ui/desktop";
import { pageLabel } from "@/features/browser/webviews/pageLabel";
import { openFavorite, removeFavorite } from "./browserActions";
import { changeLibrary, useBrowserLibrary, type SavedSite, type WebTab } from "./browserTabs";
import { ExtensionIcon } from "./ExtensionIcon";
import { extensionAction, openExtension, useExtensions, useExtensionsLoaded } from "./extensions";
import { SiteMark } from "./SiteMark";

/** A tab keeps its favorite's id after it moves on, so the site has to match too. */
const onFavorite = (tab: WebTab | undefined, site: SavedSite) =>
  tab?.favorite === site.id && new URL(tab.url).origin === new URL(site.url).origin;

/** The person's favorites, as the toolkit's row and the Browser page's sidebar both show them. */
export function useFavorites(tab: WebTab | undefined) {
  const { favorites } = useBrowserLibrary();
  const [renaming, setRenaming] = useState<string | null>(null);
  const renamed = favorites.find((site) => site.id === renaming);
  return {
    favorites: favorites.map((site) => ({
      id: site.id,
      label: pageLabel(site.url, site.title),
      icon: <SiteMark url={site.url} icon={site.icon} />,
      current: onFavorite(tab, site),
      menu: (
        <>
          <MenuItem icon={Pencil} label="Rename" onSelect={() => setRenaming(site.id)} />
          <MenuItem
            icon={StarOff}
            label="Remove from favorites"
            onSelect={() => removeFavorite(site.id)}
          />
        </>
      ),
    })),
    onOpen: (id: string) => {
      const site = favorites.find((item) => item.id === id);
      if (site) openFavorite(site);
    },
    onMove: (ids: string[]) =>
      changeLibrary((library) => ({
        ...library,
        favorites: ids.flatMap((id) => library.favorites.find((site) => site.id === id) ?? []),
      })),
    dialog: renamed ? (
      <RenameItemDialog
        key={renamed.id}
        title="Rename favorite"
        initialName={pageLabel(renamed.url, renamed.title)}
        onConfirm={async (name) =>
          changeLibrary((library) => ({
            ...library,
            favorites: library.favorites.map((site) =>
              site.id === renamed.id ? { ...site, title: name } : site,
            ),
          }))
        }
        onClose={() => setRenaming(null)}
      />
    ) : null,
  };
}

/** The extensions the person pinned, as buttons; nothing while there are none. */
export function usePinnedExtensions() {
  const extensions = useExtensions((state) => state.items);
  useExtensionsLoaded();
  const pinned = extensions.filter(
    (item) => item.pinned && ["Open", "Options"].includes(extensionAction(item)),
  );
  return pinned.length
    ? pinned.map((item) => (
        <IconButton
          key={item.id}
          label={item.name}
          onClick={(event) =>
            openExtension(item, event.currentTarget, extensionAction(item) === "Options")
          }
        >
          <ExtensionIcon extension={item} />
        </IconButton>
      ))
    : undefined;
}

/** Under the address: the person's favorites and their pinned extensions, once they have any. */
export function FavoritesBar({ tab }: { tab?: WebTab }) {
  const { dialog, ...favorites } = useFavorites(tab);
  const pinned = usePinnedExtensions();
  if (!favorites.favorites.length && !pinned) return null;
  return (
    <>
      <BrowserFavoritesBar {...favorites} end={pinned} />
      {dialog}
    </>
  );
}
