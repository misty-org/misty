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
  notify,
  SettingsRow,
  SettingsSection,
  StoreDetails,
  StoreInfo,
  StorePreviews,
  StoreSheetSection,
  Text,
  useConfirmDelete,
} from "@misty/ui";
import { DownloadControls } from "./DownloadControls";
import { exploreApps, type ExploreCatalogApp, type ExploreInstalledApps } from "./explore_apps";
import { failureText, useCategories } from "./explore_index";
import { appProgress } from "./explore_updates";
import type { BarAction } from "./explore_view";
import { ActionButton } from "./StoreActions";

export const megabytes = (bytes: number) => `${Math.max(1, Math.round(bytes / 1_000_000))} MB`;

const downloadProgress = (apps: ExploreInstalledApps, app: ExploreCatalogApp) => {
  const download = apps.downloadOf(app.id);
  if (!download) return undefined;
  return { value: download.total ? download.received / download.total : 0 };
};

export function AppLogo({
  app,
  size = "index",
}: {
  app: ExploreCatalogApp;
  size?: "index" | "sheet";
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

export function AppDetails({ apps, app }: { apps: ExploreInstalledApps; app: ExploreCatalogApp }) {
  const { action, dialog } = useAppAction(apps, app);
  const { confirm, dialog: confirmDialog } = useConfirmDelete();
  const here = apps.versionOf(app.id);
  const download = apps.downloadOf(app.id);
  return (
    <StoreDetails
      logo={<AppLogo app={app} size="sheet" />}
      title={app.name}
      maker={app.maker}
      action={
        download ? (
          <DownloadControls
            name={app.name}
            value={appProgress(download)?.value}
            paused={Boolean(download.paused)}
            onPause={() => apps.pause(app.id)}
            onResume={() => apps.resume(app.id)}
            onStop={() => apps.stop(app.id)}
          />
        ) : (
          <ActionButton action={action} size="md" label={app.name} />
        )
      }
      uninstall={
        here !== undefined
          ? {
              disabled: Boolean(download),
              onSelect: () =>
                void confirm({
                  title: `Uninstall ${app.name}?`,
                  what: `${app.name} is taken off this computer. What it saved stays in your Projects' artifacts.`,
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
    </StoreDetails>
  );
}

export function useAppCategories(listed: readonly ExploreCatalogApp[]) {
  const categories = useCategories();
  const known = new Set(categories.map((one) => one.id));
  const filed = (app: ExploreCatalogApp) =>
    app.category && known.has(app.category) ? app.category : "general";
  return categories
    .map((one) => ({ ...one, apps: listed.filter((app) => filed(app) === one.id) }))
    .filter((one) => one.apps.length);
}
