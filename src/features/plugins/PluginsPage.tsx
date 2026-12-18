import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Button, PluginCatalog, PluginReview, Text } from "@misty/ui";
import { revokeBrowserHost } from "./browser_scripts";
import { canonicalConsentKey, ESCALATION_WARNING, grantExtensionConsent } from "./consent";
import { usePluginLibrary, type Installation } from "./library";
import { bundled, inspect, maxManifestBytes, type Release } from "./manifest";
import { OFFICIAL_REMOTE_MCP_DIRECTORY } from "./mcp_directory";
import { PluginPanelHost } from "./PluginPanelHost";
import { PluginApprovalSections } from "./PluginApprovalSections";
import { ExternalConnectorsSection } from "./ExternalConnectorsSection";
import { HerdrPluginInstallDialog } from "./HerdrPluginInstallDialog";
import { card, contributionDetails, label } from "./plugin_labels";
import { SpaceBundleBanner } from "./SpaceBundleBanner";
import { usePluginPanels, type PluginPanelEntry } from "./plugin_surfaces";
import { usePluginServers } from "./use_plugin_servers";
import { useUnifiedExtensions } from "./use_unified_extensions";
import {
  buildUnifiedReview,
  hostPluginCard,
  providerSkillCard,
  remoteMcpCard,
  type UnifiedReviewTarget,
} from "./unified_cards";
import { confirmAction } from "@/shared/lib/confirm_action";
import {
  browseEnabledCatalogs,
  downloadRelease,
  fetchKillList,
  type CatalogListing,
} from "./api/catalog";
import { CatalogSourcesBar } from "./CatalogSourcesBar";
import { useCatalogPreferences } from "./catalog_preferences";
import {
  fetchSpaceExtensionBundle,
  spaceIdFromScope,
  type SpaceBundleItem,
} from "./api/space_bundles";
import { loadPluginFolder } from "./folder";

type Review = { release: Release; revision: number; current?: Installation };
const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

export function PluginsPage({ scope, route }: { scope: string; route?: string }) {
  const { installed, revision, error, refresh, write } = usePluginLibrary(scope);
  const unified = useUnifiedExtensions(scope);
  const registeredPanels = usePluginPanels();
  const routePanelKey = route ? new URLSearchParams(route.split("?")[1]).get("panel") : null;
  const [openPanelKey, setOpenPanelKey] = useState<string | null>(null);
  const [dismissedRoutePanel, setDismissedRoutePanel] = useState<string | null>(null);
  const activePanelKey =
    openPanelKey ?? (routePanelKey && routePanelKey !== dismissedRoutePanel ? routePanelKey : null);
  const activePanel: PluginPanelEntry | undefined = activePanelKey
    ? registeredPanels.find((p) => p.panelKey === activePanelKey)
    : undefined;
  const [remote, setRemote] = useState<CatalogListing[]>();
  const catalogPrefs = useCatalogPreferences(scope);
  const spaceId = spaceIdFromScope(scope);
  const [spaceBundle, setSpaceBundle] = useState<SpaceBundleItem[]>([]);
  useEffect(() => {
    if (!spaceId) {
      setSpaceBundle([]);
      return;
    }
    let active = true;
    void fetchSpaceExtensionBundle(spaceId).then((items) => {
      if (active) setSpaceBundle(items);
    });
    return () => {
      active = false;
    };
  }, [spaceId]);
  const fetching = useRef<AbortController | null>(null);
  useLayoutEffect(
    () => () => {
      fetching.current?.abort();
      fetching.current = null;
    },
    [scope],
  );
  const [review, setReview] = useState<Review>();
  const [unifiedReview, setUnifiedReview] = useState<UnifiedReviewTarget>();
  const [installingHerdr, setInstallingHerdr] = useState(false);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string>();
  const catalog = new Map(bundled.map((r) => [r.key, r]));
  const records = new Map(installed.map((row) => [row.release.key, row]));
  for (const { release } of installed)
    if (!catalog.has(release.key)) catalog.set(release.key, release);
  const cards = new Map(
    Array.from(catalog, ([key, release]) => [key, card(release, records.get(key))]),
  );
  for (const { key, release: listing, description, id, sourceId } of remote ?? []) {
    const row = records.get(key);
    cards.set(key, {
      id: key,
      name: listing.name ?? id,
      description,
      version: listing.version,
      source: sourceId === "community" ? "Community catalog" : "Orca catalog",
      enabled: row?.enabled,
      update: !!row && row.release.pin?.contentHash !== listing.contentHash,
      tags: [...new Set(listing.contributes?.map((item) => label(item.kind)))],
      preview: listing.themePreview,
    });
  }
  for (const plugin of unified.hostPlugins) {
    const entry = hostPluginCard(plugin);
    cards.set(entry.id, entry);
  }
  for (const skill of unified.providerSkills) {
    const entry = providerSkillCard(skill);
    cards.set(entry.id, entry);
  }
  for (const mcp of OFFICIAL_REMOTE_MCP_DIRECTORY) {
    const connection = unified.connectedApps.find((app) => app.url === mcp.url);
    const entry = remoteMcpCard(mcp, connection);
    cards.set(entry.id, entry);
  }
  async function fetchCatalog(listing?: CatalogListing) {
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
        if (fetching.current === controller) open(release);
      } else {
        const next = await browseEnabledCatalogs(controller.signal, {
          includeOfficialExecutables: catalogPrefs.includeOfficialExecutables,
          includeCommunity: catalogPrefs.includeCommunity,
          killList,
        });
        if (fetching.current === controller) setRemote(next);
      }
    } catch (cause) {
      if (fetching.current === controller)
        setFailure(
          controller.signal.aborted
            ? "The catalog request timed out. Try again."
            : "Couldn’t load the catalog release. " + message(cause),
        );
    } finally {
      window.clearTimeout(timeout);
      controller.abort();
      if (fetching.current === controller) {
        fetching.current = null;
        setBusy(false);
      }
    }
  }
  function open(release: Release) {
    setFailure(undefined);
    setUnifiedReview(undefined);
    setReview({ release, revision, current: records.get(release.key) });
  }
  async function read(file: File | File[]) {
    setBusy(true);
    try {
      if (Array.isArray(file)) return open(await loadPluginFolder(file));
      if (file.size > maxManifestBytes) throw new Error("The manifest exceeds 128 KB.");
      open(inspect(await file.text()));
    } catch (e) {
      setFailure(message(e));
    } finally {
      setBusy(false);
    }
  }
  async function apply(edit: Parameters<typeof write>[1], keepOpen = false): Promise<boolean> {
    if (!review || busy) return false;
    setBusy(true);
    setFailure(undefined);
    try {
      await write(review.revision, edit);
      if (keepOpen) {
        setReview((prev) => (prev ? { ...prev, revision: prev.revision + 1 } : undefined));
      } else {
        setReview(undefined);
      }
      return true;
    } catch (e) {
      if ("remove" in edit) throw e;
      setFailure(message(e));
      return false;
    } finally {
      setBusy(false);
    }
  }
  async function runUnifiedAction(fn: () => Promise<void>) {
    if (busy) return;
    setBusy(true);
    setFailure(undefined);
    try {
      await fn();
    } catch (e) {
      setFailure(message(e));
    } finally {
      setBusy(false);
    }
  }
  const release = review?.release;
  const current = release ? (records.get(release.key) ?? review?.current) : review?.current;
  const stale = !!review && revision !== review.revision;
  const setup = usePluginServers(scope, review, stale);
  const changed = current?.release.identity !== release?.identity;
  const releasePermissions = release
    ? [...release.manifest.capabilities.map((c) => c.kind), ...release.mistyCapabilities]
    : [];
  const currentPermissions = current
    ? [
        ...current.release.manifest.capabilities.map((c) => c.kind),
        ...current.release.mistyCapabilities,
      ]
    : [];
  const escalated =
    !!current &&
    !!release &&
    changed &&
    canonicalConsentKey(release.profile, release.workerSpec?.runtime, releasePermissions) !==
      canonicalConsentKey(
        current.release.profile,
        current.release.workerSpec?.runtime,
        currentPermissions,
      );
  const reviewWarnings = release
    ? escalated
      ? [...release.warnings, ESCALATION_WARNING]
      : release.warnings
    : [];
  const unifiedProps = unifiedReview
    ? buildUnifiedReview(
        unifiedReview,
        {
          hostPlugins: unified.hostPlugins,
          providerSkills: unified.providerSkills,
          mcpEntries: OFFICIAL_REMOTE_MCP_DIRECTORY,
          connectedApps: unified.connectedApps,
        },
        {
          onToggleHost: (name, enabled) =>
            void runUnifiedAction(() => unified.toggleHostPlugin(name, enabled)),
          onRemoveHost: async (name) => {
            await runUnifiedAction(async () => {
              await unified.uninstallHostPlugin(name);
              setUnifiedReview(undefined);
            });
          },
          onUpdateHost: (plugin) =>
            void runUnifiedAction(() => unified.installHostPlugin(plugin.source, plugin.name)),
          onConnectMcp: (entry) => void runUnifiedAction(() => unified.connectRemoteMcp(entry)),
          onDisconnectMcp: (id) => unified.disconnectRemoteMcp(id),
        },
      )
    : null;
  const anyReview = !!review || !!unifiedProps || !!activePanel;
  const firstPanel =
    review && release && current?.enabled && !changed
      ? release.manifest.contributes.panels[0]
        ? {
            key: `${release.key}:${release.manifest.contributes.panels[0].id}`,
            title: release.manifest.contributes.panels[0].title,
          }
        : release.tuiPanels[0]
          ? {
              key: `${release.key}:tui:${release.tuiPanels[0].id}`,
              title: release.tuiPanels[0].title,
            }
          : undefined
      : undefined;
  return (
    <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto">
      {activePanel && (
        <div className="flex h-full min-h-0 flex-col">
          <div className="flex items-center gap-2 border-b px-4 py-2">
            <Button
              variant="quiet"
              size="sm"
              onClick={() => {
                setOpenPanelKey(null);
                setDismissedRoutePanel(routePanelKey);
              }}
            >
              Plugins
            </Button>
            <Text size="body" weight="semibold" tone="bright">
              {activePanel.title}
            </Text>
          </div>
          <PluginPanelHost panel={activePanel} />
        </div>
      )}
      <div hidden={anyReview}>
        <SpaceBundleBanner
          spaceId={spaceId}
          items={spaceBundle}
          installed={installed}
          busy={busy}
          onReview={(item) => {
            const match = remote?.find(
              (entry) => entry.id === item.id || entry.key === `catalog.${item.id}`,
            );
            if (match) void fetchCatalog(match);
            else void fetchCatalog();
          }}
        />
        <CatalogSourcesBar
          scope={scope}
          prefs={catalogPrefs}
          onChanged={() => setRemote(undefined)}
        />
        <PluginCatalog
          entries={Array.from(cards.values())}
          onBrowse={!remote ? () => void fetchCatalog() : undefined}
          catalogBusy={busy && !!fetching.current}
          busy={busy || (!error && revision < 0)}
          error={anyReview ? undefined : (error ?? failure)}
          onOpen={(key) => {
            if (busy) return;
            if (key.startsWith("host:")) {
              setFailure(undefined);
              setUnifiedReview({ kind: "host", name: key.slice("host:".length) });
              return;
            }
            if (key.startsWith("skill:")) {
              setFailure(undefined);
              setUnifiedReview({ kind: "skill", id: key.slice("skill:".length) });
              return;
            }
            if (key.startsWith("mcp:")) {
              setFailure(undefined);
              setUnifiedReview({ kind: "mcp", id: key.slice("mcp:".length) });
              return;
            }
            const local = catalog.get(key);
            if (local) open(local);
            else void fetchCatalog(remote?.find((entry) => entry.key === key));
          }}
          onImport={read}
          onImportFolder={read}
          onRefresh={() => {
            setFailure(undefined);
            void refresh();
            void unified.refresh();
            if (remote) void fetchCatalog();
          }}
        />
        <div className="mx-auto flex w-full max-w-5xl items-center justify-end px-5 pb-4">
          <Button variant="secondary" size="sm" onClick={() => setInstallingHerdr(true)}>
            Install Herdr plugin
          </Button>
        </div>
        <ExternalConnectorsSection />
      </div>
      <HerdrPluginInstallDialog
        open={installingHerdr}
        busy={busy}
        onClose={() => setInstallingHerdr(false)}
        onInstall={(source, name) => unified.installHostPlugin(source, name)}
      />
      {unifiedProps && (
        <PluginReview
          {...unifiedProps}
          busy={busy}
          error={failure}
          onClose={() => {
            setFailure(undefined);
            setUnifiedReview(undefined);
          }}
        />
      )}
      {review && release && (
        <>
          {firstPanel && (
            <div className="mx-auto flex w-full max-w-3xl justify-end px-5 pt-3">
              <Button
                onClick={() => {
                  setReview(undefined);
                  setOpenPanelKey(firstPanel.key);
                }}
              >
                Open {firstPanel.title}
              </Button>
            </div>
          )}
          <PluginReview
            entry={card(release, current)}
            profile={release.profile}
            pin={release.pin}
            onReviewUpdate={
              current && !changed && cards.get(release.key)?.update
                ? () => void fetchCatalog(remote?.find((e) => e.key === release.key))
                : undefined
            }
            warnings={reviewWarnings}
            permissions={releasePermissions}
            installLabel={escalated ? "Approve & Update" : undefined}
            blocked={[
              ...release.unsupported,
              ...(stale ? ["The library changed. Close this review and open it again."] : []),
            ]}
            contributions={contributionDetails(release)}
            settings={release.manifest.contributes.settings.map((field) => ({
              key: field.key,
              title: field.title,
              description: field.description,
              type: field.type,
              value: current?.settings?.[field.key],
              defaultValue: field.default,
              enumValues: field.enum,
              enumLabels: field.enumLabels,
              minimum: field.minimum,
              maximum: field.maximum,
              maxLength: field.maxLength,
              multiline: field.multiline,
              placeholder: field.placeholder,
              onChange:
                current && !changed && !stale
                  ? (value) => void apply({ setSetting: release.key, key: field.key, value }, true)
                  : undefined,
            }))}
            palettes={release.palettes.map(({ kind, title, mode, id }) => ({
              title,
              type: [
                kind === "icons" ? "File icons" : kind === "terminal" ? "Terminal" : "App",
                mode !== "unknown" && mode,
              ]
                .filter(Boolean)
                .join(" / "),
              active: current?.selected?.[kind] === id,
              onChoose:
                !changed && current?.enabled
                  ? () => void apply({ choose: release.key, kind, id })
                  : undefined,
            }))}
            busy={busy || setup.pending}
            servers={setup.servers}
            error={error ?? failure}
            installedVersion={current?.release.manifest.version}
            previousVersion={current?.previous?.manifest.version}
            onInstall={
              changed
                ? async () => {
                    const needsPrompt =
                      release.key.startsWith("community.") ||
                      (release.key.startsWith("catalog.") && release.profile !== "data");
                    if (needsPrompt) {
                      const ok = await confirmAction(
                        `Install ${release.manifest.name} (${release.profile}) from the plugin catalog?`,
                      );
                      if (!ok) return;
                    }
                    const ok = await apply({ install: release });
                    if (ok) {
                      void grantExtensionConsent({
                        installId: release.key,
                        executionProfile: release.profile,
                        workerRuntime: release.workerSpec?.runtime,
                        capabilities: releasePermissions,
                      });
                    }
                  }
                : undefined
            }
            onToggle={!changed ? () => void apply({ toggle: release.key }) : undefined}
            onRemove={
              current && !stale
                ? async () => {
                    const ok = await apply({ remove: release.key });
                    if (ok) void revokeBrowserHost(release.key);
                  }
                : undefined
            }
            onRollback={
              current?.previous && !changed && !stale
                ? () => void apply({ rollback: release.key })
                : undefined
            }
            onClose={() => {
              setFailure(undefined);
              setReview(undefined);
            }}
          />
          <PluginApprovalSections release={release} installed={Boolean(current && !changed)} />
        </>
      )}
    </div>
  );
}
