import { RefreshCw } from "lucide-react";
import { useState, type ReactNode } from "react";
import {
  AppLogoImage,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ErrorState,
  FeatureCard,
  FeatureRow,
  notify,
  SettingsRow,
  SettingsSection,
  StoreInfo,
  StorePreviews,
  StoreSection,
  StoreSheet,
  StoreSheetSection,
  StoreSkeleton,
  StoreTile,
  StoreTiles,
  Text,
  useConfirmDelete,
} from "@misty/ui";
import { exploreApps, type ExploreCatalogApp, type ExploreInstalledApps } from "./explore_apps";
import {
  failureText,
  matching,
  sortedApps,
  useCategories,
  usePicks,
  wordsMatch,
  type ExploreSort,
} from "./explore_index";
import { useExploreNav, type BarAction } from "./explore_view";
import { ActionButton, SeeAll } from "./ListingRows";

export const megabytes = (bytes: number) => `${Math.max(1, Math.round(bytes / 1_000_000))} MB`;

const downloadProgress = (apps: ExploreInstalledApps, app: ExploreCatalogApp) => {
  const download = apps.downloadOf(app.id);
  if (!download) return undefined;
  return { value: download.total ? download.received / download.total : 0 };
};

export function AppLogo({
  app,
  size = "card",
}: {
  app: ExploreCatalogApp;
  size?: "card" | "item" | "sheet";
}) {
  return (
    <AppLogoImage
      src={exploreApps().catalogLogoUrl(app)}
      name={app.name}
      size={size}
      render={app.icon_render}
    />
  );
}

function PermissionLines({
  apps,
  permissions,
}: {
  apps: ExploreInstalledApps;
  permissions: string[];
}) {
  return (
    <ul className="m-0 grid list-none gap-1 p-0">
      {permissions.map((permission) => (
        <li key={permission}>
          <Text size="body" wrap>
            {apps.permissionLine(permission)}
          </Text>
        </li>
      ))}
    </ul>
  );
}

function ApproveAppDialog({
  apps,
  app,
  open,
  onOpenChange,
  onAllow,
}: {
  apps: ExploreInstalledApps;
  app: ExploreCatalogApp;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onAllow: () => void;
}) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{`What ${app.name} can do`}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <PermissionLines apps={apps} permissions={app.permissions} />
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" size="lg" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button
            variant="primary"
            size="lg"
            onClick={() => {
              onOpenChange(false);
              onAllow();
            }}
          >
            Allow
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function useAppAction(
  apps: ExploreInstalledApps,
  app: ExploreCatalogApp,
): { action: BarAction | null; dialog: ReactNode } {
  const [busy, setBusy] = useState(false);
  const [asking, setAsking] = useState(false);
  const here = apps.versionOf(app.id);
  const approved = apps.approvedOf(app.id);
  const label = here === undefined ? "added" : "updated";
  const progress = downloadProgress(apps, app);
  const install = async () => {
    setBusy(true);
    try {
      await apps.install(app.id, app.version, app.permissions);
    } catch (reason) {
      notify({ message: failureText(reason, `${app.name} couldn't be ${label}.`), tone: "error" });
    } finally {
      setBusy(false);
    }
  };
  const asks =
    here === undefined
      ? app.permissions
      : app.permissions.filter((permission) => !approved.includes(permission));
  const get = () => {
    if (asks.length) setAsking(true);
    else void install();
  };
  const dialog = (
    <ApproveAppDialog
      apps={apps}
      app={app}
      open={asking}
      onOpenChange={setAsking}
      onAllow={() => void install()}
    />
  );
  if (progress)
    return {
      action: {
        label: here === undefined ? "Get" : "Update",
        variant: "get",
        progress,
        onClick: get,
      },
      dialog,
    };
  if (here !== undefined && here !== app.version)
    return { action: { label: "Update", variant: "get", disabled: busy, onClick: get }, dialog };
  if (here !== undefined)
    return {
      action: { label: "Open", variant: "secondary", onClick: () => apps.open(app.id) },
      dialog,
    };
  return { action: { label: "Get", variant: "get", disabled: busy, onClick: get }, dialog };
}

export function AppItem({ apps, app }: { apps: ExploreInstalledApps; app: ExploreCatalogApp }) {
  const nav = useExploreNav();
  const { action, dialog } = useAppAction(apps, app);
  return (
    <>
      <StoreTile
        logo={<AppLogo app={app} />}
        title={app.name}
        line={app.description ?? `By ${app.maker}`}
        action={<ActionButton action={action} label={app.name} />}
        onOpen={() => nav.open({ kind: "apps", id: app.id })}
      />
      {dialog}
    </>
  );
}

export function FeaturedApps({ spaceId }: { spaceId: string }) {
  const nav = useExploreNav();
  const apps = exploreApps().useExploreInstalledApps(spaceId);
  const picks = apps.listed.filter((app): app is ExploreCatalogApp & { banner: string } =>
    Boolean(app.banner),
  );
  if (!picks.length) return null;
  return (
    <FeatureRow>
      {picks.slice(0, 2).map((app) => (
        <FeatureCard
          key={app.id}
          banner={app.banner}
          eyebrow={`By ${app.maker}`}
          title={app.name}
          line={app.description}
          onOpen={() => nav.open({ kind: "apps", id: app.id })}
        />
      ))}
    </FeatureRow>
  );
}

export function PickedApps({ spaceId }: { spaceId: string }) {
  const apps = exploreApps().useExploreInstalledApps(spaceId);
  const picks = usePicks() ?? [];
  if (!apps.loaded) return null;
  return (
    <>
      {picks.map((pick) => {
        const shown = pick.apps.flatMap((id) => apps.listed.filter((app) => app.id === id));
        if (!shown.length) return null;
        return (
          <StoreSection key={pick.id} title={pick.title} detail={pick.detail}>
            <StoreTiles label={pick.title}>
              {shown.map((app) => (
                <AppItem key={app.id} apps={apps} app={app} />
              ))}
            </StoreTiles>
          </StoreSection>
        );
      })}
    </>
  );
}

export function AppsSection({
  spaceId,
  query = "",
  limit,
  onSeeAll,
  quiet = false,
}: {
  spaceId: string;
  query?: string;
  limit?: number;
  onSeeAll?: () => void;
  quiet?: boolean;
}) {
  const apps = exploreApps().useExploreInstalledApps(spaceId);
  const listed = apps.listed.filter((app) =>
    wordsMatch(query, app.name, app.description, app.maker),
  );
  if (apps.error && !quiet)
    return (
      <ErrorState
        inline
        title="Apps couldn't load"
        line={apps.error}
        action={{ label: "Try again", icon: RefreshCw, variant: "secondary", onClick: apps.reload }}
      />
    );
  if (!apps.loaded && !apps.error) return <StoreSkeleton label="Apps" look="tiles" items={4} />;
  if (!listed.length) return null;
  const shown = limit ? listed.slice(0, limit) : listed;
  return (
    <StoreSection
      title="Apps"
      action={onSeeAll && listed.length > shown.length ? <SeeAll onClick={onSeeAll} /> : undefined}
    >
      <StoreTiles label="Apps">
        {shown.map((app) => (
          <AppItem key={app.id} apps={apps} app={app} />
        ))}
      </StoreTiles>
    </StoreSection>
  );
}

const CATEGORY_TILES = 8;

export function useAppCategories(listed: readonly ExploreCatalogApp[]) {
  const categories = useCategories();
  const known = new Set(categories.map((one) => one.id));
  const filed = (app: ExploreCatalogApp) =>
    app.category && known.has(app.category) ? app.category : "general";
  return categories
    .map((one) => ({ ...one, apps: listed.filter((app) => filed(app) === one.id) }))
    .filter((one) => one.apps.length);
}

function AppsFailed({ apps }: { apps: ExploreInstalledApps }) {
  return (
    <ErrorState
      inline
      title="Apps couldn't load"
      line={apps.error}
      action={{ label: "Try again", icon: RefreshCw, variant: "secondary", onClick: apps.reload }}
    />
  );
}

export function AppsPage({ spaceId, sort }: { spaceId: string; sort: ExploreSort }) {
  const nav = useExploreNav();
  const apps = exploreApps().useExploreInstalledApps(spaceId);
  const groups = useAppCategories(sortedApps(apps.listed, sort));
  if (apps.error) return <AppsFailed apps={apps} />;
  if (!apps.loaded) return <StoreSkeleton label="Apps" look="tiles" items={4} />;
  if (!apps.listed.length)
    return <EmptyState inline title="No apps yet" line="Misty's registry lists none." />;
  return (
    <>
      <FeaturedApps spaceId={spaceId} />
      {groups.map((group) => (
        <StoreSection
          key={group.id}
          title={group.name}
          action={
            group.apps.length > CATEGORY_TILES ? (
              <SeeAll onClick={() => nav.go({ at: "apps", category: group.id })} />
            ) : undefined
          }
        >
          <StoreTiles label={group.name}>
            {group.apps.slice(0, CATEGORY_TILES).map((app) => (
              <AppItem key={app.id} apps={apps} app={app} />
            ))}
          </StoreTiles>
        </StoreSection>
      ))}
    </>
  );
}

export function AppCategoryPage({
  spaceId,
  category,
  query,
  sort,
}: {
  spaceId: string;
  category: string;
  query: string;
  sort: ExploreSort;
}) {
  const apps = exploreApps().useExploreInstalledApps(spaceId);
  const group = useAppCategories(sortedApps(apps.listed, sort)).find((one) => one.id === category);
  if (apps.error) return <AppsFailed apps={apps} />;
  if (!apps.loaded) return <StoreSkeleton label="Apps" look="tiles" items={8} />;
  if (!group)
    return (
      <EmptyState
        inline
        title="No apps here yet"
        line="Misty's registry lists none in this category."
      />
    );
  const shown = matching(group.apps, query, (app) => [app.name, app.description, app.maker]);
  if (!shown.length)
    return (
      <EmptyState inline title="No results" line={`Nothing here matches “${query.trim()}”.`} />
    );
  return (
    <StoreTiles label={group.name}>
      {shown.map((app) => (
        <AppItem key={app.id} apps={apps} app={app} />
      ))}
    </StoreTiles>
  );
}

export function AppSheet({
  spaceId,
  id,
  onClose,
}: {
  spaceId: string;
  id: string;
  onClose: () => void;
}) {
  const apps = exploreApps().useExploreInstalledApps(spaceId);
  const app = apps.listed.find((one) => one.id === id);
  if (!app) return null;
  return <AppSheetBody apps={apps} app={app} onClose={onClose} />;
}

function AppSheetBody({
  apps,
  app,
  onClose,
}: {
  apps: ExploreInstalledApps;
  app: ExploreCatalogApp;
  onClose: () => void;
}) {
  const { action, dialog } = useAppAction(apps, app);
  const { confirm, dialog: confirmDialog } = useConfirmDelete();
  const here = apps.versionOf(app.id);
  return (
    <StoreSheet
      open
      onOpenChange={(open) => !open && onClose()}
      logo={<AppLogo app={app} size="sheet" />}
      title={app.name}
      maker={app.maker}
      action={<ActionButton action={action} size="md" label={app.name} />}
      uninstall={
        here !== undefined
          ? {
              onSelect: () =>
                void confirm({
                  title: `Uninstall ${app.name}?`,
                  what: `${app.name} is taken off this computer. What it saved stays in each Space's Files.`,
                  confirmLabel: "Uninstall",
                  onConfirm: async () => {
                    await apps.remove(app.id);
                  },
                }),
            }
          : undefined
      }
      facts={[
        { label: "Version", value: here ?? app.version },
        { label: "Size", value: megabytes(app.size) },
        ...(app.license ? [{ label: "License", value: app.license }] : []),
        { label: "Source", value: app.upstream.includes("github.com") ? "GitHub" : app.upstream },
      ]}
    >
      {app.description ? (
        <Text as="p" size="body" wrap className="m-0">
          {app.description}
        </Text>
      ) : null}
      {app.screenshots?.length ? (
        <StorePreviews
          previews={app.screenshots.map((src, index) => ({
            src,
            alt: `${app.name}, picture ${index + 1}`,
          }))}
        />
      ) : null}
      {app.permissions.length ? (
        <StoreSheetSection title="What it can do">
          <PermissionLines apps={apps} permissions={app.permissions} />
        </StoreSheetSection>
      ) : null}
      {here !== undefined ? (
        <SettingsSection title="On this computer">
          <SettingsRow
            label={`Version ${here}`}
            description={here === app.version ? "Up to date" : `${app.version} is out`}
          />
        </SettingsSection>
      ) : null}
      <StoreSheetSection title="Information">
        <StoreInfo
          items={[
            { label: "Made by", value: app.maker },
            { label: "Source", value: app.upstream },
            ...(app.license ? [{ label: "License", value: app.license }] : []),
            { label: "Version", value: app.version },
          ]}
        />
      </StoreSheetSection>
      {dialog}
      {confirmDialog}
    </StoreSheet>
  );
}
