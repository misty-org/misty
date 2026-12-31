import {
  ArrowRightToLine,
  Copy,
  CopyPlus,
  EyeOff,
  FolderOpen,
  Layers,
  Pencil,
  Plus,
  RotateCcw,
  RotateCw,
  SquareX,
  Star,
  StarOff,
  Ungroup,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { MenuItem, MenuSeparator, MenuSubmenu, notify, TabGroupDot } from "@misty-ui/desktop";
import { addFavorite, removeFavorite } from "./browserActions";
import {
  addTab,
  groupTab,
  reopenGroup,
  updateTab,
  useBrowserLibrary,
  useBrowserTabs,
  type WebTab,
  type WebTabGroup,
} from "./browserTabs";
import { closeTab, reloadPage, toggleMute, useLivePage } from "./webPages";

const groupName = (group: WebTabGroup) => group.title || "Unnamed group";

/** A tab's right-click menu. */
export function TabMenu({
  tab,
  onRename,
  onEditGroup,
  onHide,
}: {
  tab: WebTab;
  onRename(id: string): void;
  onEditGroup(id: string): void;
  /** Takes the browser out of the toolkit with its tabs still open. */
  onHide?(): void;
}) {
  const groups = useBrowserTabs((state) => state.groups);
  const kept = useBrowserTabs((state) => state.kept);
  const { favorites } = useBrowserLibrary();
  const favorite = favorites.find((site) => site.id === tab.favorite);
  const page = useLivePage(tab.id);
  const tabs = useBrowserTabs((state) => state.tabs);
  const others = tabs.filter((item) => item.id !== tab.id);
  const after = tabs.slice(tabs.findIndex((item) => item.id === tab.id) + 1);
  const close = (list: readonly WebTab[]) => list.forEach((item) => closeTab(item.id));
  return (
    <>
      <MenuItem
        icon={RotateCw}
        label="Reload"
        disabled={!page.view}
        onSelect={() => reloadPage(tab.id)}
      />
      <MenuItem
        icon={CopyPlus}
        label="Duplicate"
        onSelect={() =>
          addTab(tab.url, {
            after: tab.id,
            title: tab.title,
            icon: tab.icon,
            profileId: tab.profileId,
          })
        }
      />
      <MenuItem
        icon={page.muted ? Volume2 : VolumeX}
        label={page.muted ? "Unmute" : "Mute"}
        disabled={!page.view}
        onSelect={() => toggleMute(tab.id)}
      />
      <MenuItem
        icon={Copy}
        label="Copy link"
        onSelect={() =>
          void navigator.clipboard
            .writeText(tab.url)
            .catch(() => notify({ message: "The link couldn't be copied.", tone: "error" }))
        }
      />
      <MenuSeparator />
      {favorite ? (
        <MenuItem
          icon={StarOff}
          label="Remove from favorites"
          onSelect={() => removeFavorite(favorite.id)}
        />
      ) : (
        <MenuItem icon={Star} label="Add to favorites" onSelect={() => addFavorite(tab.id)} />
      )}
      <MenuSubmenu icon={Layers} label="Add tab to group" width="sm">
        <MenuItem
          icon={Plus}
          label="New group"
          onSelect={() => {
            const id = groupTab(tab.id, "new");
            if (id) onEditGroup(id);
          }}
        />
        {groups.map((group) => (
          <MenuItem
            key={group.id}
            icon={<TabGroupDot color={group.color} />}
            label={groupName(group)}
            disabled={group.id === tab.group}
            onSelect={() => groupTab(tab.id, group.id)}
          />
        ))}
      </MenuSubmenu>
      {tab.group ? (
        <MenuItem
          icon={Ungroup}
          label="Remove from group"
          onSelect={() => groupTab(tab.id, null)}
        />
      ) : null}
      {kept.length ? (
        <MenuSubmenu icon={FolderOpen} label="Reopen saved group" width="sm">
          {kept.map(({ group }) => (
            <MenuItem
              key={group.id}
              icon={<TabGroupDot color={group.color} />}
              label={groupName(group)}
              onSelect={() => reopenGroup(group.id)}
            />
          ))}
        </MenuSubmenu>
      ) : null}
      <MenuSeparator />
      <MenuItem icon={Pencil} label="Rename" onSelect={() => onRename(tab.id)} />
      {tab.name ? (
        <MenuItem
          icon={RotateCcw}
          label="Use page title"
          onSelect={() => updateTab(tab.id, { name: undefined })}
        />
      ) : null}
      <MenuSeparator />
      <MenuItem icon={X} label="Close" onSelect={() => closeTab(tab.id)} />
      <MenuItem
        icon={SquareX}
        label="Close other tabs"
        disabled={!others.length}
        onSelect={() => close(others)}
      />
      <MenuItem
        icon={ArrowRightToLine}
        label="Close tabs to the right"
        disabled={!after.length}
        onSelect={() => close(after)}
      />
      {onHide ? (
        <>
          <MenuSeparator />
          <MenuItem icon={EyeOff} label="Hide browser tabs" onSelect={onHide} />
        </>
      ) : null}
    </>
  );
}
