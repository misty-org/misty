import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  Download,
  FilePlus2,
  FolderOpen,
  RefreshCw,
  SlidersHorizontal,
  Terminal,
} from "lucide-react";
import {
  ChoiceGroup,
  FileInput,
  FramedBar,
  FramedPage,
  IconButton,
  Popover,
  PopoverContent,
  PopoverTrigger,
  SearchField,
  Switch,
  Text,
} from "@misty/ui";
import {
  browseEnabledCatalogs,
  downloadRelease,
  fetchKillList,
  type CatalogListing,
} from "@/features/plugins/api/catalog";
import {
  setCatalogPreferences,
  useCatalogPreferences,
} from "@/features/plugins/catalog_preferences";
import { loadPluginFolder } from "@/features/plugins/folder";
import { HerdrPluginInstallDialog } from "@/features/plugins/HerdrPluginInstallDialog";
import { usePluginLibrary } from "@/features/plugins/library";
import { bundled, inspect, maxManifestBytes, type Release } from "@/features/plugins/manifest";
import { buildPluginCardEntries } from "@/features/plugins/plugin_page_helpers";
import { useUnifiedExtensions } from "@/features/plugins/use_unified_extensions";
import { globalPagePath } from "./shell_modes";
import { HubConnectorsView } from "./hub/HubConnectorsView";
import { HubExtensionsView, type ExtensionReviewState } from "./hub/HubExtensionsView";
import { HubInstalledView, type InstalledJumpTarget } from "./hub/HubInstalledView";
import { HubMcpView } from "./hub/HubMcpView";
import { HubSkillsView } from "./hub/HubSkillsView";

export type HubTab = "extensions" | "discover" | "installed" | "connectors" | "skills" | "mcp";
type PrimaryHubTab = "extensions" | "connectors" | "skills" | "mcp";

const HUB_PRIMARY_TABS: readonly { value: PrimaryHubTab; label: string }[] = [
  { value: "extensions", label: "Extensions" },
  { value: "connectors", label: "Connectors" },
  { value: "skills", label: "Skills" },
  { value: "mcp", label: "MCP" },
];

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

function parseHubView(
  route: string,
  fallback: HubTab,
): { view: PrimaryHubTab | "installed" } {
  const params = new URLSearchParams(route.split("?")[1]?.split("#")[0] ?? "");
  if (params.has("panel")) return { view: "extensions" };
  const raw = params.get("tab");
  if (raw === "installed") return { view: "installed" };
  if (raw === "connectors" || raw === "skills" || raw === "mcp") return { view: raw };
  if (raw === "extensions" || raw === "discover") return { view: "extensions" };
  if (fallback === "installed") return { view: "installed" };
  if (fallback === "connectors" || fallback === "skills" || fallback === "mcp") {
    return { view: fallback };
  }
  return { view: "extensions" };
}

export function HubPage({
  scope,
  pluginScopeId,
  route,
  initialTab = "extensions",
}: {
  scope: string;
  pluginScopeId: string;
  route: string;
  initialTab?: HubTab;
}) {
  const navigate = useNavigate();
  const { view } = parseHubView(route, initialTab);
  const activeTab: PrimaryHubTab | "" = view === "installed" ? "" : view;

  const [query, setQuery] = useState("");
  const [refreshToken, setRefreshToken] = useState(0);
  const [menuOpen, setMenuOpen] = useState(false);
  const [installingHerdr, setInstallingHerdr] = useState(false);
  const [selectedByTab, setSelectedByTab] = useState<Partial<Record<PrimaryHubTab, string>>>({});

  // Shared plugin library & remote catalog state (powers Extensions, Installed, and update dot)
  const { installed, revision, error: libraryError, refresh: refreshLibrary, write } =
    usePluginLibrary(pluginScopeId);
  const unified = useUnifiedExtensions(pluginScopeId);
  const catalogPrefs = useCatalogPreferences(pluginScopeId);
  const [remote, setRemote] = useState<CatalogListing[]>();
  const [review, setReview] = useState<ExtensionReviewState>();
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string>();
  const fetching = useRef<AbortController | null>(null);
  const manifestInputRef = useRef<HTMLInputElement>(null);
  const folderInputRef = useRef<HTMLInputElement>(null);

  useLayoutEffect(
    () => () => {
      fetching.current?.abort();
      fetching.current = null;
    },
    [pluginScopeId],
  );

  const fetchCatalog = async (listing?: CatalogListing) => {
    if (busy || fetching.current) return;
    const controller = new AbortController();
    fetching.current = controller;
    const timeout = window.setTimeout(() => controller.abort(), 45000);
    setBusy(true);
    setFailure(undefined);
    try {
      const killList = await fetchKillList(controller.signal).catch(() => null);
      if (listing) {
        const release = await downloadRelease(listing, controller.signal, {
          killList,
          allowExecutables: catalogPrefs.includeOfficialExecutables,
          allowCommunity: catalogPrefs.includeCommunity,
        });
        if (fetching.current === controller) {
          setReview({ release, revision, current: records.get(release.key) });
        }
      } else {
        const next = await browseEnabledCatalogs(controller.signal, {
          includeOfficialExecutables: catalogPrefs.includeOfficialExecutables,
          includeCommunity: catalogPrefs.includeCommunity,
          killList,
        });
        if (fetching.current === controller) setRemote(next);
      }
    } catch (cause) {
      if (fetching.current === controller) {
        setFailure(
          controller.signal.aborted
            ? "The catalog request timed out. Try again."
            : "Couldn't load the catalog release. " + message(cause),
        );
      }
    } finally {
      window.clearTimeout(timeout);
      controller.abort();
      if (fetching.current === controller) {
        fetching.current = null;
        setBusy(false);
      }
    }
  };

  const catalog = new Map<string, Release>(bundled.map((r) => [r.key, r]));
  const records = new Map(installed.map((row) => [row.release.key, row]));
  for (const { release } of installed) {
    if (!catalog.has(release.key)) catalog.set(release.key, release);
  }

  const autoFetchedScope = useRef<string | null>(null);
  const fetchCatalogRef = useRef(fetchCatalog);
  fetchCatalogRef.current = fetchCatalog;
  useEffect(() => {
    if (remote !== undefined || busy || fetching.current) return;
    if (autoFetchedScope.current === pluginScopeId) return;
    autoFetchedScope.current = pluginScopeId;
    void fetchCatalogRef.current();
  }, [remote, busy, pluginScopeId]);

  const extensionEntries = buildPluginCardEntries({
    catalog,
    records,
    remote,
    unified,
    mode: "discover",
  });

  // Dot-only update badge on the global Installed icon button (no numeric count).
  const hasUpdates = extensionEntries.some((entry) => Boolean(entry.update));

  const go = (next: PrimaryHubTab | "installed") => {
    navigate(
      next === "extensions"
        ? globalPagePath("hub")
        : `${globalPagePath("hub")}?tab=${encodeURIComponent(next)}`,
      { replace: true },
    );
  };

  const handleImport = async (file: File | File[]) => {
    setBusy(true);
    setFailure(undefined);
    try {
      const release = Array.isArray(file)
        ? await loadPluginFolder(file)
        : file.size > maxManifestBytes
          ? (() => {
              throw new Error("The manifest exceeds 128 KB.");
            })()
          : inspect(await file.text());
      setReview({ release, revision, current: records.get(release.key) });
      go("extensions");
    } catch (e) {
      setFailure(message(e));
      go("extensions");
    } finally {
      setBusy(false);
    }
  };

  const handleRefreshAll = () => {
    setFailure(undefined);
    setRefreshToken((v) => v + 1);
    void refreshLibrary();
    void unified.refresh();
    void fetchCatalog();
  };

  const handleOpenInstalledItem = (target: InstalledJumpTarget) => {
    setSelectedByTab((prev) => ({ ...prev, [target.tab]: target.selectedId }));
    go(target.tab);
  };

  return (
    <FramedPage
      toolbar={
        <FramedBar
          aria-label="Hub navigation"
          start={
            <ChoiceGroup<PrimaryHubTab>
              label="Hub sections"
              track="bare"
              value={(activeTab || "extensions") as PrimaryHubTab}
              onChange={(next) => go(next)}
              options={HUB_PRIMARY_TABS}
              className={
                view === "installed"
                  ? "[&_[aria-checked=true]]:bg-transparent [&_[aria-checked=true]]:text-cream-muted"
                  : undefined
              }
            />
          }
        >
          <div className="flex items-center gap-1.5">
            <SearchField
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onClear={() => setQuery("")}
              placeholder="Search"
              containerClassName="w-40 sm:w-52"
            />

            <IconButton
              label={hasUpdates ? "Installed (updates available)" : "Installed"}
              aria-pressed={view === "installed"}
              data-active={view === "installed" ? "true" : undefined}
              onClick={() => go(view === "installed" ? "extensions" : "installed")}
              className="relative"
            >
              <Download />
              {hasUpdates ? (
                <span
                  aria-hidden
                  data-slot="hub-update-dot"
                  className="pointer-events-none absolute top-1.5 right-1.5 size-2 rounded-full bg-tone-blue"
                />
              ) : null}
            </IconButton>

            <Popover open={menuOpen} onOpenChange={setMenuOpen}>
              <PopoverTrigger asChild>
                <IconButton label="Sources and import">
                  <SlidersHorizontal />
                </IconButton>
              </PopoverTrigger>
              <PopoverContent align="end" kind="list" size="sm">
                <div className="flex flex-col gap-2.5">
                    <div className="flex flex-col gap-0.5">
                      <Text size="caption" weight="medium" tone="muted" className="px-2 pb-1">
                        Import
                      </Text>
                      <button
                        type="button"
                        onClick={() => {
                          setMenuOpen(false);
                          manifestInputRef.current?.click();
                        }}
                        className="flex h-8 cursor-pointer items-center gap-2 rounded-md px-2 text-left text-meta text-cream hover:bg-control-hover"
                      >
                        <FilePlus2 className="size-4 text-cream-muted" strokeWidth={1.75} />
                        <span className="flex-1">Import manifest</span>
                        <span className="text-caption text-cream-muted">.json</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          setMenuOpen(false);
                          folderInputRef.current?.click();
                        }}
                        className="flex h-8 cursor-pointer items-center gap-2 rounded-md px-2 text-left text-meta text-cream hover:bg-control-hover"
                      >
                        <FolderOpen className="size-4 text-cream-muted" strokeWidth={1.75} />
                        <span className="flex-1">Import folder</span>
                        <span className="text-caption text-cream-muted">local</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          setMenuOpen(false);
                          setInstallingHerdr(true);
                        }}
                        className="flex h-8 cursor-pointer items-center gap-2 rounded-md px-2 text-left text-meta text-cream hover:bg-control-hover"
                      >
                        <Terminal className="size-4 text-cream-muted" strokeWidth={1.75} />
                        <span className="flex-1">Install Herdr plugin</span>
                        <span className="text-caption text-cream-muted">git</span>
                      </button>
                    </div>

                    <div className="flex flex-col gap-2 border-t border-charcoal-border px-2 pt-2.5">
                      <Text size="caption" weight="medium" tone="muted">
                        Catalog sources
                      </Text>
                      <div className="flex items-center justify-between gap-2">
                        <Text size="caption">Official executables</Text>
                        <Switch
                          aria-label="Official plugins with panels or workers"
                          checked={catalogPrefs.includeOfficialExecutables}
                          onCheckedChange={(checked) => {
                            setCatalogPreferences(pluginScopeId, {
                              includeOfficialExecutables: checked,
                            });
                            setRemote(undefined);
                          }}
                        />
                      </div>
                      <div className="flex items-center justify-between gap-2">
                        <Text size="caption">Community catalog</Text>
                        <Switch
                          aria-label="Community catalog"
                          checked={catalogPrefs.includeCommunity}
                          onCheckedChange={(checked) => {
                            setCatalogPreferences(pluginScopeId, { includeCommunity: checked });
                            setRemote(undefined);
                          }}
                        />
                      </div>
                    </div>

                    <div className="border-t border-charcoal-border pt-2">
                      <button
                        type="button"
                        onClick={() => {
                          setMenuOpen(false);
                          handleRefreshAll();
                        }}
                        className="flex h-8 w-full cursor-pointer items-center gap-2 rounded-md px-2 text-left text-meta text-cream hover:bg-control-hover"
                      >
                        <RefreshCw className="size-4 text-cream-muted" strokeWidth={1.75} />
                        <span>Refresh all</span>
                      </button>
                    </div>
                  </div>
                </PopoverContent>
              </Popover>
          </div>
        </FramedBar>
      }
    >
      {/* Hidden local file/folder pickers driven by the Sources & import popover */}
      <FileInput
        aria-label="Plugin manifest"
        ref={manifestInputRef}
        accept=".json,application/json"
        onChange={(event) => {
          const file = event.target.files?.[0];
          event.target.value = "";
          if (file) void handleImport(file);
        }}
      />
      <FileInput
        aria-label="Plugin folder"
        multiple
        ref={(node) => {
          if (node) node.setAttribute("webkitdirectory", "");
          folderInputRef.current = node;
        }}
        onChange={(event) => {
          const files = Array.from(event.target.files ?? []);
          event.target.value = "";
          if (files.length) void handleImport(files);
        }}
      />

      {view === "installed" ? (
        <HubInstalledView
          query={query}
          refreshToken={refreshToken}
          extensions={extensionEntries}
          connectedApps={unified.connectedApps}
          onOpen={handleOpenInstalledItem}
        />
      ) : view === "connectors" ? (
        <HubConnectorsView
          query={query}
          refreshToken={refreshToken}
          initialSelectedId={selectedByTab.connectors}
        />
      ) : view === "skills" ? (
        <HubSkillsView
          key={scope}
          scope={scope}
          query={query}
          refreshToken={refreshToken}
          initialSelectedId={selectedByTab.skills}
        />
      ) : view === "mcp" ? (
        <HubMcpView
          query={query}
          refreshToken={refreshToken}
          connectedApps={unified.connectedApps}
          onConnectMcp={(entry) => unified.connectRemoteMcp(entry)}
          onDisconnectMcp={(id) => unified.disconnectRemoteMcp(id)}
          initialSelectedId={selectedByTab.mcp}
        />
      ) : (
        <HubExtensionsView
          scope={pluginScopeId}
          route={route}
          query={query}
          entries={extensionEntries}
          catalog={catalog}
          records={records}
          remote={remote}
          hostPlugins={unified.hostPlugins}
          revision={revision}
          busy={busy || (!libraryError && revision < 0)}
          error={libraryError ?? failure}
          write={write}
          onFetchListing={fetchCatalog}
          onToggleHost={(name, enabled) => unified.toggleHostPlugin(name, enabled)}
          onRemoveHost={(name) => unified.uninstallHostPlugin(name)}
          onUpdateHost={(plugin) => unified.installHostPlugin(plugin.source, plugin.name)}
          review={review}
          setReview={setReview}
          initialSelectedId={selectedByTab.extensions}
        />
      )}

      <HerdrPluginInstallDialog
        open={installingHerdr}
        busy={busy}
        onClose={() => setInstallingHerdr(false)}
        onInstall={(source, name) => unified.installHostPlugin(source, name)}
      />
    </FramedPage>
  );
}
