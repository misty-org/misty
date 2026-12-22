import { useEffect, useState } from "react";
import {
  Badge,
  Button,
  EmptyState,
  HubEntryRow,
  HubFilterChips,
  HubInspector,
  HubRegistryLayout,
  PluginReview,
  PluginSettingsSection,
  Text,
  type PluginCardEntry,
} from "@misty/ui";
import { confirmAction } from "@/shared/lib/confirm_action";
import { revokeBrowserHost } from "@/features/plugins/browser_scripts";
import { canonicalConsentKey, ESCALATION_WARNING, grantExtensionConsent } from "@/features/plugins/consent";
import { type Installation, type PluginSettingValue } from "@/features/plugins/library";
import { type Release } from "@/features/plugins/manifest";
import { PluginApprovalSections } from "@/features/plugins/PluginApprovalSections";
import { PluginPanelHost } from "@/features/plugins/PluginPanelHost";
import { card, contributionDetails } from "@/features/plugins/plugin_labels";
import { SpaceBundleBanner } from "@/features/plugins/SpaceBundleBanner";
import { usePluginPanels, type PluginPanelEntry } from "@/features/plugins/plugin_surfaces";
import { usePluginServers } from "@/features/plugins/use_plugin_servers";
import {
  fetchSpaceExtensionBundle,
  spaceIdFromScope,
  type SpaceBundleItem,
} from "@/features/plugins/api/space_bundles";
import type { CatalogListing } from "@/features/plugins/api/catalog";
import type { HostPluginInfo } from "@/features/plugins/use_unified_extensions";
import { markForExtension } from "./brand_helpers";

export type ExtensionReviewState = {
  release: Release;
  revision: number;
  current?: Installation;
};

type ExtensionFilter = "all" | "misty" | "herdr" | "themes" | "catalog";

const FILTER_OPTIONS: readonly { value: ExtensionFilter; label: string }[] = [
  { value: "all", label: "All" },
  { value: "misty", label: "Bundled" },
  { value: "herdr", label: "Herdr" },
  { value: "themes", label: "Themes" },
  { value: "catalog", label: "Catalog" },
];

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

function matchesFilter(entry: PluginCardEntry, filter: ExtensionFilter): boolean {
  if (filter === "all") return true;
  if (filter === "misty") return entry.id.startsWith("bundled.") || entry.source === "Misty";
  if (filter === "herdr") return entry.id.startsWith("host:") || entry.source === "Herdr Shell";
  if (filter === "themes") {
    return (
      Boolean(entry.preview?.length) ||
      entry.tags.some((t) => {
        const lower = t.toLowerCase();
        return lower.includes("theme") || lower.includes("font") || lower.includes("icon");
      })
    );
  }
  return entry.source.toLowerCase().includes("catalog");
}

export function HubExtensionsView({
  scope,
  route,
  query,
  entries,
  catalog,
  records,
  remote,
  hostPlugins,
  revision,
  busy,
  error,
  write,
  onFetchListing,
  onToggleHost,
  onRemoveHost,
  onUpdateHost,
  review,
  setReview,
  initialSelectedId,
}: {
  scope: string;
  route: string;
  query: string;
  entries: readonly PluginCardEntry[];
  catalog: ReadonlyMap<string, Release>;
  records: ReadonlyMap<string, Installation>;
  remote: readonly CatalogListing[] | undefined;
  hostPlugins: readonly HostPluginInfo[];
  revision: number;
  busy: boolean;
  error?: string;
  write: (
    rev: number,
    edit:
      | { install: Release }
      | { toggle: string }
      | { remove: string }
      | { rollback: string }
      | { choose: string; kind: "app" | "terminal" | "icons"; id: string }
      | { setSetting: string; key: string; value: PluginSettingValue },
  ) => Promise<void>;
  onFetchListing: (listing?: CatalogListing) => Promise<void>;
  onToggleHost: (name: string, enabled: boolean) => Promise<void>;
  onRemoveHost: (name: string) => Promise<void>;
  onUpdateHost: (plugin: HostPluginInfo) => Promise<void>;
  review: ExtensionReviewState | undefined;
  setReview: (next: ExtensionReviewState | undefined) => void;
  initialSelectedId?: string | null;
}) {
  const registeredPanels = usePluginPanels();
  const routePanelKey = new URLSearchParams(route.split("?")[1]).get("panel");
  const [openPanelKey, setOpenPanelKey] = useState<string | null>(null);
  const [dismissedRoutePanel, setDismissedRoutePanel] = useState<string | null>(null);
  const activePanelKey =
    openPanelKey ?? (routePanelKey && routePanelKey !== dismissedRoutePanel ? routePanelKey : null);
  const activePanel: PluginPanelEntry | undefined = activePanelKey
    ? registeredPanels.find((p) => p.panelKey === activePanelKey)
    : undefined;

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

  const [filter, setFilter] = useState<ExtensionFilter>("all");
  const [selectedId, setSelectedId] = useState<string | null>(
    initialSelectedId ?? entries[0]?.id ?? null,
  );
  const [mobileOpen, setMobileOpen] = useState(false);
  const [actionFailure, setActionFailure] = useState<string>();
  const [localBusy, setLocalBusy] = useState(false);

  useEffect(() => {
    if (initialSelectedId) {
      setSelectedId(initialSelectedId);
      setMobileOpen(true);
    }
  }, [initialSelectedId]);

  const q = query.trim().toLowerCase();
  const visible = entries.filter((entry) => {
    if (!matchesFilter(entry, filter)) return false;
    if (!q) return true;
    return `${entry.name} ${entry.description ?? ""} ${entry.source} ${entry.tags.join(" ")}`
      .toLowerCase()
      .includes(q);
  });

  const selectedEntry =
    visible.find((item) => item.id === selectedId) ??
    entries.find((item) => item.id === selectedId) ??
    visible[0];
  const selectedHost = selectedEntry?.id.startsWith("host:")
    ? hostPlugins.find((p) => `host:${p.name}` === selectedEntry.id)
    : undefined;
  const selectedRelease = selectedEntry ? catalog.get(selectedEntry.id) : undefined;
  const selectedRecord = selectedEntry ? records.get(selectedEntry.id) : undefined;
  const selectedRemote = selectedEntry ? remote?.find((r) => r.key === selectedEntry.id) : undefined;

  const isBusy = busy || localBusy;

  async function applyReviewEdit(
    edit: Parameters<typeof write>[1],
    keepOpen = false,
  ): Promise<boolean> {
    if (!review || isBusy) return false;
    setLocalBusy(true);
    setActionFailure(undefined);
    try {
      await write(review.revision, edit);
      if (keepOpen) {
        setReview({ ...review, revision: review.revision + 1 });
      } else {
        setReview(undefined);
      }
      return true;
    } catch (e) {
      if ("remove" in edit) throw e;
      setActionFailure(message(e));
      return false;
    } finally {
      setLocalBusy(false);
    }
  }

  async function runHostAction(fn: () => Promise<void>) {
    if (isBusy) return;
    setLocalBusy(true);
    setActionFailure(undefined);
    try {
      await fn();
    } catch (e) {
      setActionFailure(message(e));
    } finally {
      setLocalBusy(false);
    }
  }

  const openFullReview = (entry: PluginCardEntry) => {
    setActionFailure(undefined);
    const local = catalog.get(entry.id);
    if (local) {
      setReview({ release: local, revision, current: records.get(local.key) });
      return;
    }
    const remoteItem = remote?.find((r) => r.key === entry.id);
    if (remoteItem) void onFetchListing(remoteItem);
  };

  // Full panel view when user opens a plugin panel
  if (activePanel) {
    return (
      <div className="flex h-full min-h-0 flex-1 flex-col">
        <div className="flex items-center gap-2 border-b border-charcoal-border px-4 py-2">
          <Button
            variant="quiet"
            size="sm"
            onClick={() => {
              setOpenPanelKey(null);
              setDismissedRoutePanel(routePanelKey);
            }}
          >
            Extensions
          </Button>
          <Text size="body" weight="semibold" tone="bright">
            {activePanel.title}
          </Text>
        </div>
        <PluginPanelHost
          panel={activePanel}
          hostContext={{ scope, libraryScope: scope, spaceId }}
        />
      </div>
    );
  }

  // Full PluginReview screen for imports, updates, escalations, and detailed approvals
  const reviewRelease = review?.release;
  const reviewCurrent = reviewRelease
    ? (records.get(reviewRelease.key) ?? review?.current)
    : review?.current;
  const stale = !!review && revision !== review.revision;
  const setup = usePluginServers(scope, review, stale);

  if (review && reviewRelease) {
    const changed = reviewCurrent?.release.identity !== reviewRelease.identity;
    const releasePermissions = [
      ...reviewRelease.manifest.capabilities.map((c) => c.kind),
      ...reviewRelease.mistyCapabilities,
    ];
    const currentPermissions = reviewCurrent
      ? [
          ...reviewCurrent.release.manifest.capabilities.map((c) => c.kind),
          ...reviewCurrent.release.mistyCapabilities,
        ]
      : [];
    const escalated =
      !!reviewCurrent &&
      changed &&
      canonicalConsentKey(
        reviewRelease.profile,
        reviewRelease.workerSpec?.runtime,
        releasePermissions,
      ) !==
        canonicalConsentKey(
          reviewCurrent.release.profile,
          reviewCurrent.release.workerSpec?.runtime,
          currentPermissions,
        );
    const reviewWarnings = escalated
      ? [...reviewRelease.warnings, ESCALATION_WARNING]
      : reviewRelease.warnings;
    const firstPanel =
      reviewCurrent?.enabled && !changed
        ? reviewRelease.manifest.contributes.panels[0]
          ? {
              key: `${reviewRelease.key}:${reviewRelease.manifest.contributes.panels[0].id}`,
              title: reviewRelease.manifest.contributes.panels[0].title,
            }
          : reviewRelease.tuiPanels[0]
            ? {
                key: `${reviewRelease.key}:tui:${reviewRelease.tuiPanels[0].id}`,
                title: reviewRelease.tuiPanels[0].title,
              }
            : undefined
        : undefined;

    return (
      <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto">
        {firstPanel ? (
          <div className="mx-auto flex w-full max-w-3xl justify-end px-5 pt-3">
            <Button
              size="sm"
              variant="secondary"
              onClick={() => {
                setReview(undefined);
                setOpenPanelKey(firstPanel.key);
              }}
            >
              Open {firstPanel.title}
            </Button>
          </div>
        ) : null}
        <PluginReview
          entry={card(reviewRelease, reviewCurrent)}
          profile={reviewRelease.profile}
          pin={reviewRelease.pin}
          onReviewUpdate={
            reviewCurrent && !changed && remote?.find((e) => e.key === reviewRelease.key)
              ? () => void onFetchListing(remote.find((e) => e.key === reviewRelease.key))
              : undefined
          }
          warnings={reviewWarnings}
          permissions={releasePermissions}
          installLabel={escalated ? "Approve & Update" : undefined}
          blocked={[
            ...reviewRelease.unsupported,
            ...(stale ? ["The library changed. Close this review and open it again."] : []),
          ]}
          contributions={contributionDetails(reviewRelease)}
          settings={reviewRelease.manifest.contributes.settings.map((field) => ({
            key: field.key,
            title: field.title,
            description: field.description,
            type: field.type,
            value: reviewCurrent?.settings?.[field.key],
            defaultValue: field.default,
            enumValues: field.enum,
            enumLabels: field.enumLabels,
            minimum: field.minimum,
            maximum: field.maximum,
            maxLength: field.maxLength,
            multiline: field.multiline,
            placeholder: field.placeholder,
            onChange:
              reviewCurrent && !changed && !stale
                ? (value) =>
                    void applyReviewEdit({ setSetting: reviewRelease.key, key: field.key, value }, true)
                : undefined,
          }))}
          palettes={reviewRelease.palettes.map(({ kind, title, mode, id }) => ({
            title,
            type: [
              kind === "icons" ? "File icons" : kind === "terminal" ? "Terminal" : "App",
              mode !== "unknown" && mode,
            ]
              .filter(Boolean)
              .join(" / "),
            active: reviewCurrent?.selected?.[kind] === id,
            onChoose:
              !changed && reviewCurrent?.enabled
                ? () => void applyReviewEdit({ choose: reviewRelease.key, kind, id })
                : undefined,
          }))}
          busy={isBusy || setup.pending}
          servers={setup.servers}
          error={error ?? actionFailure}
          installedVersion={reviewCurrent?.release.manifest.version}
          previousVersion={reviewCurrent?.previous?.manifest.version}
          onInstall={
            changed
              ? async () => {
                  const needsPrompt =
                    reviewRelease.key.startsWith("community.") ||
                    (reviewRelease.key.startsWith("catalog.") && reviewRelease.profile !== "data");
                  if (needsPrompt) {
                    const ok = await confirmAction(
                      `Install ${reviewRelease.manifest.name} (${reviewRelease.profile}) from the plugin catalog?`,
                    );
                    if (!ok) return;
                  }
                  const ok = await applyReviewEdit({ install: reviewRelease });
                  if (ok) {
                    void grantExtensionConsent({
                      installId: reviewRelease.key,
                      executionProfile: reviewRelease.profile,
                      workerRuntime: reviewRelease.workerSpec?.runtime,
                      capabilities: releasePermissions,
                    });
                  }
                }
              : undefined
          }
          onToggle={!changed ? () => void applyReviewEdit({ toggle: reviewRelease.key }) : undefined}
          onRemove={
            reviewCurrent && !stale
              ? async () => {
                  const ok = await applyReviewEdit({ remove: reviewRelease.key });
                  if (ok) void revokeBrowserHost(reviewRelease.key);
                }
              : undefined
          }
          onRollback={
            reviewCurrent?.previous && !changed && !stale
              ? () => void applyReviewEdit({ rollback: reviewRelease.key })
              : undefined
          }
          onClose={() => {
            setActionFailure(undefined);
            setReview(undefined);
          }}
        />
        <PluginApprovalSections
          release={reviewRelease}
          installed={Boolean(reviewCurrent && !changed)}
        />
      </div>
    );
  }

  const markInfo = selectedEntry
    ? markForExtension({
        id: selectedEntry.id,
        source: selectedEntry.source,
        tags: selectedEntry.tags,
      })
    : { fallback: "extension" as const };

  const firstSelectedPanel =
    selectedRelease && selectedRecord?.enabled
      ? selectedRelease.manifest.contributes.panels[0]
        ? {
            key: `${selectedRelease.key}:${selectedRelease.manifest.contributes.panels[0].id}`,
            title: selectedRelease.manifest.contributes.panels[0].title,
          }
        : selectedRelease.tuiPanels[0]
          ? {
              key: `${selectedRelease.key}:tui:${selectedRelease.tuiPanels[0].id}`,
              title: selectedRelease.tuiPanels[0].title,
            }
          : undefined
      : undefined;

  const inspector = selectedEntry ? (
    <HubInspector
      itemKey={selectedEntry.id}
      title={selectedEntry.name}
      subtitle={`${selectedEntry.source} · ${selectedEntry.version}`}
      source={selectedEntry.source}
      summary={selectedEntry.description}
      mark={markInfo.mark}
      fallbackIcon={markInfo.fallback}
      preview={selectedEntry.preview}
      details={[
        { label: "Version", value: selectedEntry.version, mono: true },
        ...(selectedHost
          ? [
              { label: "Runtime", value: selectedHost.runtime ?? "herdr-native" },
              { label: "Location", value: selectedHost.path, mono: true },
            ]
          : selectedRelease
            ? [
                { label: "Profile", value: selectedRelease.profile },
                ...(selectedRelease.manifest.contributes.commands.length
                  ? [
                      {
                        label: "Commands",
                        value: String(selectedRelease.manifest.contributes.commands.length),
                      },
                    ]
                  : []),
              ]
            : []),
      ]}
      onClose={() => setMobileOpen(false)}
      footerStart={
        selectedHost ? (
          <Button
            size="sm"
            variant="danger"
            disabled={isBusy}
            onClick={() =>
              void runHostAction(async () => {
                await onRemoveHost(selectedHost.name);
                setSelectedId(null);
              })
            }
          >
            Remove
          </Button>
        ) : selectedRecord ? (
          <Button
            size="sm"
            variant="danger"
            disabled={isBusy}
            onClick={() =>
              void runHostAction(async () => {
                await write(revision, { remove: selectedRecord.release.key });
                void revokeBrowserHost(selectedRecord.release.key);
              })
            }
          >
            Remove
          </Button>
        ) : selectedRelease || selectedRemote ? (
          <Button size="sm" variant="quiet" disabled={isBusy} onClick={() => openFullReview(selectedEntry)}>
            Review
          </Button>
        ) : null
      }
      footerEnd={
        selectedHost ? (
          <div className="flex items-center gap-1.5">
            {selectedHost.source ? (
              <Button
                size="sm"
                variant="quiet"
                disabled={isBusy}
                onClick={() => void runHostAction(() => onUpdateHost(selectedHost))}
              >
                Update
              </Button>
            ) : null}
            <Button
              size="sm"
              variant={selectedHost.enabled ? "secondary" : "primary"}
              disabled={isBusy}
              onClick={() =>
                void runHostAction(() => onToggleHost(selectedHost.name, !selectedHost.enabled))
              }
            >
              {selectedHost.enabled ? "Disable" : "Enable"}
            </Button>
          </div>
        ) : selectedEntry.update && selectedRemote ? (
          <Button
            size="sm"
            variant="primary"
            disabled={isBusy}
            onClick={() => void onFetchListing(selectedRemote)}
          >
            Review update
          </Button>
        ) : selectedRecord ? (
          <Button
            size="sm"
            variant={selectedRecord.enabled ? "secondary" : "primary"}
            disabled={isBusy}
            onClick={() =>
              void runHostAction(() => write(revision, { toggle: selectedRecord.release.key }))
            }
          >
            {selectedRecord.enabled ? "Disable" : "Enable"}
          </Button>
        ) : (
          <Button
            size="sm"
            variant="primary"
            disabled={isBusy}
            onClick={() => openFullReview(selectedEntry)}
          >
            Review & install
          </Button>
        )
      }
    >
      {actionFailure ? (
        <Text size="caption" tone="danger" role="alert">
          {actionFailure}
        </Text>
      ) : null}
      {selectedEntry.tags.length > 0 ? (
        <div className="flex flex-wrap gap-1.5">
          {selectedEntry.tags.map((tag) => (
            <Badge key={tag} variant="outline">
              {tag}
            </Badge>
          ))}
        </div>
      ) : null}
      {firstSelectedPanel ? (
        <Button
          size="sm"
          variant="secondary"
          onClick={() => setOpenPanelKey(firstSelectedPanel.key)}
        >
          Open {firstSelectedPanel.title}
        </Button>
      ) : null}
      {selectedRelease && selectedRecord && selectedRelease.manifest.contributes.settings.length > 0 ? (
        <PluginSettingsSection
          settings={selectedRelease.manifest.contributes.settings.map((field) => ({
            key: field.key,
            title: field.title,
            description: field.description,
            type: field.type,
            value: selectedRecord.settings?.[field.key],
            defaultValue: field.default,
            enumValues: field.enum,
            enumLabels: field.enumLabels,
            minimum: field.minimum,
            maximum: field.maximum,
            maxLength: field.maxLength,
            multiline: field.multiline,
            placeholder: field.placeholder,
            onChange: (value: PluginSettingValue) =>
              void runHostAction(() =>
                write(revision, { setSetting: selectedRelease.key, key: field.key, value }),
              ),
          }))}
        />
      ) : null}
      {selectedHost ? (
        <Text size="caption" tone="muted" wrap>
          Discovered from ~/.misty/plugins or ~/.config/herdr/plugins on this device.
        </Text>
      ) : null}
    </HubInspector>
  ) : null;

  return (
    <HubRegistryLayout
      banner={
        <>
          <SpaceBundleBanner
            spaceId={spaceId}
            items={spaceBundle}
            installed={[...records.values()]}
            busy={isBusy}
            onReview={(item) => {
              const match = remote?.find(
                (entry) => entry.id === item.id || entry.key === `catalog.${item.id}`,
              );
              if (match) void onFetchListing(match);
              else void onFetchListing();
            }}
          />
          {error ? (
            <div className="rounded-lg border border-danger/30 bg-danger-wash px-3 py-2 text-caption text-danger">
              {error}
            </div>
          ) : null}
        </>
      }
      subHeader={
        <HubFilterChips
          ariaLabel="Extension filter"
          options={FILTER_OPTIONS}
          value={filter}
          onChange={setFilter}
        />
      }
      inspector={inspector}
      mobileInspectorOpen={mobileOpen}
      mobileInspectorTitle={selectedEntry?.name ?? "Extension details"}
      onMobileInspectorOpenChange={setMobileOpen}
    >
      {visible.length === 0 ? (
        <EmptyState
          title="No matching extensions"
          line={
            busy
              ? "Loading catalog…"
              : "Try clearing your search, switching filters, or importing a local plugin."
          }
        />
      ) : (
        visible.map((entry, idx) => {
          const info = markForExtension({
            id: entry.id,
            source: entry.source,
            tags: entry.tags,
          });
          const installed = entry.enabled !== undefined;
          return (
            <HubEntryRow
              key={entry.id}
              id={entry.id}
              index={idx}
              name={entry.name}
              summary={entry.description}
              source={entry.source}
              meta={entry.version}
              mark={info.mark}
              fallbackIcon={info.fallback}
              preview={entry.preview}
              active={selectedEntry?.id === entry.id}
              installed={installed}
              live={Boolean(entry.enabled)}
              statusLabel={
                installed ? (entry.statusLabel ?? (entry.enabled ? "Active" : "Disabled")) : undefined
              }
              hasUpdate={entry.update}
              actionLabel={
                entry.update ? "Update" : installed ? "Manage" : "Review"
              }
              onSelect={() => {
                setSelectedId(entry.id);
                setMobileOpen(true);
              }}
              onAction={() => {
                setSelectedId(entry.id);
                if (entry.update || !installed) openFullReview(entry);
                else setMobileOpen(true);
              }}
            />
          );
        })
      )}
    </HubRegistryLayout>
  );
}
