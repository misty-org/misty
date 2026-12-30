import {
  AppWindow,
  Bookmark,
  BookMarked,
  Code2,
  Cookie,
  Copy,
  Crosshair,
  Download,
  Ellipsis,
  ExternalLink,
  FileDown,
  FileText,
  HatGlasses,
  History,
  Minus,
  MonitorSmartphone,
  Palette,
  PenTool,
  Plus,
  Printer,
  Puzzle,
  Search,
  Settings,
  SquareStack,
  Star,
  Trash2,
  UserRound,
  Wrench,
  ZoomIn,
} from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuSubmenu,
  MenuTrigger,
  notify,
  Pressable,
  Text,
} from "@misty/ui";
import { useBrowserProfiles } from "@/features/browser/settings/browser_profiles";
import { appearanceOptions, pageAppearance } from "@/features/browser/settings/browser_display";
import { openSettings } from "@/features/settings";
import { invokeShortcutCommand, ShortcutText } from "@/features/shortcuts";
import { pageLabel } from "@/features/browser/webviews/page_label";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { newPrivateTab, newTab, openFavorite, toggleBookmark } from "./browser_actions";
import { addTab, reopenTab, useBrowserLibrary, useBrowserTabs, type WebTab } from "./browser_tabs";
import { ExtensionIcon } from "./ExtensionIcon";
import {
  addExtension,
  extensionAction,
  openExtension,
  storeAddress,
  useExtensions,
} from "./extensions";
import { useFindRequest } from "./find_request";
import {
  startElementPick,
  startPageAnnotation,
  stopElementPick,
  usePageAnnotate,
} from "./page_annotate_store";
import { SiteMark } from "./SiteMark";
import { setViewportAppearance, toggleViewportBar, useTabViewport } from "./viewport_store";
import {
  downloadFrom,
  inspectPage,
  printPage,
  savePdf,
  setZoom,
  stepZoom,
  useLivePage,
  zoomLevels,
} from "./web_pages";

const recentLimit = 8;
const failed = (message: string) => () => notify({ message, tone: "error" });

function ZoomRow({ tab, zoom }: { tab?: string; zoom: number }) {
  const actions = [
    {
      label: "Zoom out",
      content: <Minus />,
      off: zoom <= zoomLevels[0]!,
      run: (id: string) => stepZoom(id, -1),
    },
    {
      label: "Reset zoom to 100%",
      content: `${Math.round(zoom * 100)}%`,
      off: zoom === 1,
      run: (id: string) => setZoom(id, 1),
    },
    {
      label: "Zoom in",
      content: <Plus />,
      off: zoom >= zoomLevels.at(-1)!,
      run: (id: string) => stepZoom(id, 1),
    },
  ];
  return (
    <MenuItem
      icon={ZoomIn}
      label="Zoom"
      onSelect={(event) => event.preventDefault()}
      onKeyDown={(event) => {
        const step = event.key === "ArrowLeft" ? -1 : event.key === "ArrowRight" ? 1 : 0;
        if (!step || !tab) return;
        event.preventDefault();
        event.stopPropagation();
        stepZoom(tab, step);
      }}
      shortcut={
        <span role="group" aria-label="Zoom controls" className="flex items-center gap-0.5">
          {actions.map(({ label, content, off, run }) => (
            <Pressable
              key={label}
              wash="control"
              aria-label={label}
              tabIndex={-1}
              disabled={!tab || off}
              className="grid h-6 min-w-6 place-items-center rounded-md px-1 tabular-nums disabled:opacity-40"
              onPointerDown={(event) => event.stopPropagation()}
              onClick={(event) => {
                event.stopPropagation();
                if (tab) run(tab);
              }}
            >
              <Text bare size="control" tone="default">
                {content}
              </Text>
            </Pressable>
          ))}
        </span>
      }
    />
  );
}

export type BrowserDialog =
  | "history"
  | "bookmarks"
  | "downloads"
  | "extensions"
  | "tabs"
  | "clear"
  | "import-cookies"
  | "new-profile";

/** The browser menu at the end of the address. */
export function BrowserMenu({
  tab,
  onOpen,
  onSwitchProfile,
}: {
  tab?: WebTab;
  onOpen(dialog: BrowserDialog): void;
  onSwitchProfile?(profileId: string | null): void;
}) {
  const page = useLivePage(tab?.id ?? null);
  const closed = useBrowserTabs((state) => state.closed);
  const person = useBrowserTabs((state) => state.person);
  const profiles = useBrowserProfiles(person || undefined);
  const { bookmarks, favorites } = useBrowserLibrary();
  const extensions = useExtensions((state) => state.items);
  const viewport = useTabViewport(tab);
  const picking = usePageAnnotate((state) => Boolean(tab && state.picking?.tabId === tab.id));
  const capturing = usePageAnnotate((state) => state.capturing);
  const live = Boolean(page.view) && !page.failure;
  const privateTab = Boolean(tab?.private);
  const url = tab?.url ?? "";
  const saved = bookmarks.some((site) => site.url === url);
  const activeProfile =
    tab && !tab.private && tab.profileId
      ? profiles.find((profile) => profile.id === tab.profileId)
      : undefined;
  return (
    <DropdownMenu>
      <MenuTrigger iconOnly size="sm" icon={Ellipsis} label="Browser menu" />
      <DropdownMenuContent align="start" width="lg">
        {hasTauriInternals() ? (
          <MenuItem
            icon={Cookie}
            label="Import cookies…"
            disabled={!person}
            onSelect={() => onOpen("import-cookies")}
          />
        ) : null}
        <MenuSubmenu
          icon={UserRound}
          label={activeProfile ? `Profile, ${activeProfile.name}` : "Profile"}
          disabled={Boolean(tab?.private)}
          reason={tab?.private ? "Private tabs don't use a profile." : undefined}
          width="lg"
        >
          {tab && !tab.private ? (
            <>
              <MenuRadioGroup
                value={activeProfile?.id ?? "default"}
                onValueChange={(value) => onSwitchProfile?.(value === "default" ? null : value)}
              >
                <MenuRadioItem value="default" label="Default" />
                {profiles.map((profile) => (
                  <MenuRadioItem
                    key={profile.id}
                    value={profile.id}
                    label={profile.name}
                    state={
                      profile.lastCookieImport?.browser ? (
                        <Text size="caption" tone="muted">
                          {profile.lastCookieImport.browser}
                        </Text>
                      ) : undefined
                    }
                  />
                ))}
              </MenuRadioGroup>
              <MenuSeparator />
            </>
          ) : null}
          <MenuItem
            icon={Plus}
            label="New profile…"
            disabled={!person}
            onSelect={() => onOpen("new-profile")}
          />
          <MenuItem
            icon={Settings}
            label="Manage profiles…"
            onSelect={() => openSettings("browser")}
          />
        </MenuSubmenu>
        <MenuSeparator />
        <MenuItem
          icon={<Bookmark fill={saved ? "currentColor" : "none"} />}
          label={saved ? "Remove bookmark" : "Bookmark this page"}
          disabled={!tab}
          onSelect={() => tab && toggleBookmark(tab.id)}
        />
        <MenuSubmenu icon={Puzzle} label="Extensions">
          {extensions.length ? (
            extensions.map((extension) => {
              const action = extensionAction(extension);
              return (
                <MenuItem
                  key={extension.id}
                  icon={<ExtensionIcon extension={extension} />}
                  label={extension.name}
                  count={action === "Open" ? undefined : action}
                  onSelect={() => {
                    if (action === "Manage") return onOpen("extensions");
                    if (action === "Reinstall") return void addExtension(extension.id);
                    openExtension(
                      extension,
                      document.querySelector("[data-browser-address]"),
                      action === "Options",
                    );
                  }}
                />
              );
            })
          ) : (
            <MenuItem label="No extensions installed" disabled />
          )}
          <MenuSeparator />
          <MenuItem label="Chrome Web Store" onSelect={() => void addTab(storeAddress)} />
          <MenuItem label="Manage extensions" onSelect={() => onOpen("extensions")} />
        </MenuSubmenu>
        <MenuSeparator />
        <MenuItem
          icon={Plus}
          label="New tab"
          shortcut={<ShortcutText commandId="workspace.new_tab" />}
          onSelect={() => newTab()}
        />
        <MenuItem icon={HatGlasses} label="New private tab" onSelect={newPrivateTab} />
        <MenuItem
          icon={AppWindow}
          label="New window"
          shortcut={<ShortcutText commandId="workspace.new_window" />}
          onSelect={() => void invokeShortcutCommand("workspace.new_window")}
        />
        <MenuItem icon={SquareStack} label="Search tabs…" onSelect={() => onOpen("tabs")} />
        <MenuSeparator />
        <MenuSubmenu icon={History} label="History" width="lg">
          <MenuItem
            icon={History}
            label="Show all history"
            shortcut={<ShortcutText commandId="browser.history" />}
            onSelect={() => onOpen("history")}
          />
          <MenuSeparator />
          {closed.length ? (
            closed
              .slice(0, recentLimit)
              .map(({ tab: last }, index) => (
                <MenuItem
                  key={last.id}
                  icon={<SiteMark url={last.url} icon={last.icon} />}
                  label={pageLabel(last.url, last.title)}
                  shortcut={
                    index === 0 ? <ShortcutText commandId="workspace.reopen_tab" /> : undefined
                  }
                  onSelect={() => void reopenTab(index)}
                />
              ))
          ) : (
            <MenuItem label="No recently closed tabs" disabled />
          )}
        </MenuSubmenu>
        <MenuSubmenu icon={Star} label="Favorites" width="lg">
          {favorites.length ? (
            favorites.map((site) => (
              <MenuItem
                key={site.id}
                icon={<SiteMark url={site.url} icon={site.icon} />}
                label={pageLabel(site.url, site.title)}
                onSelect={() => openFavorite(site)}
              />
            ))
          ) : (
            <MenuItem label="No favorites yet" disabled />
          )}
        </MenuSubmenu>
        <MenuItem icon={BookMarked} label="Bookmarks" onSelect={() => onOpen("bookmarks")} />
        <MenuItem icon={Download} label="Downloads" onSelect={() => onOpen("downloads")} />
        <MenuItem icon={Trash2} label="Clear browsing data…" onSelect={() => onOpen("clear")} />
        <MenuSeparator />
        <ZoomRow tab={live ? tab?.id : undefined} zoom={page.zoom} />
        <MenuItem
          icon={MonitorSmartphone}
          label="Responsive viewport"
          disabled={!tab}
          count={
            viewport.mode === "device" ? (
              <Text size="caption" tone="muted" className="tabular-nums">
                {viewport.width} × {viewport.height}
              </Text>
            ) : undefined
          }
          onSelect={() => tab && toggleViewportBar(tab.id)}
        />
        <MenuItem
          icon={Crosshair}
          label={picking ? "Stop picking element" : "Pick element for chat"}
          disabled={!live || privateTab}
          reason={privateTab ? "Private tabs can't be shared with agents." : undefined}
          onSelect={() => (picking ? stopElementPick() : void startElementPick(tab))}
        />
        <MenuItem
          icon={PenTool}
          label="Annotate page"
          disabled={!live || privateTab || capturing}
          reason={privateTab ? "Private tabs can't be captured for chat." : undefined}
          onSelect={() => void startPageAnnotation(tab)}
        />
        <MenuItem
          icon={Search}
          label="Find…"
          shortcut={<ShortcutText commandId="browser.find_in_page" />}
          disabled={!live}
          onSelect={() => useFindRequest.getState().ask()}
        />
        <MenuSubmenu icon={Wrench} label="More tools" width="lg">
          <MenuSubmenu icon={Palette} label="Website appearance" disabled={!tab}>
            <MenuRadioGroup
              value={viewport.appearance}
              onValueChange={(value) => tab && setViewportAppearance(tab.id, pageAppearance(value))}
            >
              {appearanceOptions.map((option) => (
                <MenuRadioItem key={option.value} value={option.value} label={option.label} />
              ))}
            </MenuRadioGroup>
          </MenuSubmenu>
          <MenuSeparator />
          <MenuItem
            icon={Printer}
            label="Print…"
            disabled={!live}
            onSelect={() =>
              tab && void printPage(tab.id).catch(failed("This page couldn't print."))
            }
          />
          <MenuItem
            icon={FileText}
            label="Save as PDF"
            disabled={!live}
            onSelect={() =>
              tab && void savePdf(tab.id).catch(failed("This page couldn't be saved."))
            }
          />
          <MenuItem
            icon={FileDown}
            label="Save page"
            disabled={!live}
            onSelect={() =>
              tab &&
              void downloadFrom(tab.id, tab.url).catch(failed("This page couldn't be saved."))
            }
          />
          <MenuSeparator />
          <MenuItem
            icon={Copy}
            label="Copy link"
            disabled={!url}
            onSelect={() =>
              void navigator.clipboard.writeText(url).catch(failed("The link couldn't be copied."))
            }
          />
          <MenuItem
            icon={ExternalLink}
            label="Open in default browser"
            disabled={!url}
            onSelect={() => void openExternalLink(url).catch(failed("The link couldn't open."))}
          />
          <MenuSeparator />
          <MenuItem
            icon={Code2}
            label="Developer tools"
            shortcut={<ShortcutText commandId="browser.devtools" />}
            disabled={!live}
            onSelect={() =>
              tab && void inspectPage(tab.id).catch(failed("The developer tools didn't open."))
            }
          />
        </MenuSubmenu>
        <MenuItem icon={Settings} label="Settings" onSelect={() => openSettings("browser")} />
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
