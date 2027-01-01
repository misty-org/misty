import { Download, RefreshCw, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
  AgentLogo,
  Badge,
  Button,
  ConfirmDeleteDialog,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ErrorState,
  FieldError,
  IconButton,
  ListRow,
  PaneLoading,
  Progress,
  RowGroup,
  RowTools,
  Switch,
  Text,
  notify,
} from "@misty-ui/desktop";
import {
  cliManageAPI,
  listenCliManageProgress,
  notifyCliManageChanged,
  type AvailableCliVersions,
  type CliManageInfo,
  type CliManageProgressEvent,
} from "@api/native/cliManage";
import { notifyCliConfigChanged } from "@features/agents/engine-config/channels/providers";
import { engineName } from "@features/agents/engine-config/channels/engines";
import { errorText } from "@shared/lib/format";

export function CliVersionDialog({
  engine,
  onChanged,
  onClose,
}: {
  engine: string;
  onChanged?: () => void;
  onClose: () => void;
}) {
  const name = engineName(engine);
  const [info, setInfo] = useState<CliManageInfo | null>(null);
  const [available, setAvailable] = useState<AvailableCliVersions | null>(null);
  const [loading, setLoading] = useState(true);
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [busyVersion, setBusyVersion] = useState<string | null>(null);
  const [progress, setProgress] = useState<CliManageProgressEvent | null>(null);
  const [pendingDelete, setPendingDelete] = useState<string | null>(null);

  const loadInfo = useCallback(async () => {
    setLoading(true);
    setLoadError(null);
    try {
      const next = await cliManageAPI.info(engine);
      setInfo(next);
      if (next.managedSupported) {
        const avail = await cliManageAPI.availableVersions(engine).catch(() => null);
        setAvailable(avail);
      }
    } catch (reason) {
      setLoadError(errorText(reason));
    } finally {
      setLoading(false);
    }
  }, [engine]);

  useEffect(() => {
    void loadInfo();
  }, [loadInfo]);

  useEffect(() => {
    let stop: (() => void) | null = null;
    let active = true;
    void listenCliManageProgress(engine, (event) => {
      if (!active) return;
      setProgress(event);
      if (event.phase === "done" || event.phase === "error") {
        setProgress(null);
      }
    }).then((unlisten) => {
      if (active) stop = unlisten;
      else unlisten();
    });
    return () => {
      active = false;
      stop?.();
    };
  }, [engine]);

  const notifyAllChanged = () => {
    notifyCliManageChanged();
    notifyCliConfigChanged();
    onChanged?.();
  };

  const checkUpdates = async () => {
    setCheckingUpdates(true);
    setActionError(null);
    try {
      const avail = await cliManageAPI.availableVersions(engine);
      setAvailable(avail);
    } catch (reason) {
      setActionError(errorText(reason));
    } finally {
      setCheckingUpdates(false);
    }
  };

  const installVersion = async (version: string) => {
    setBusyVersion(version);
    setActionError(null);
    try {
      const result = await cliManageAPI.install(engine, version);
      setInfo(result.info);
      setAvailable((prev) =>
        prev
          ? {
              ...prev,
              installed: prev.installed.includes(result.version)
                ? prev.installed
                : [result.version, ...prev.installed],
            }
          : prev,
      );
      notify({ message: `Installed ${name} v${result.version}` });
      notifyAllChanged();
    } catch (reason) {
      const message = errorText(reason);
      setActionError(message);
      notify({ message, tone: "error" });
    } finally {
      setBusyVersion(null);
      setProgress(null);
    }
  };

  const selectVersion = async (version: string) => {
    setBusyVersion(version);
    setActionError(null);
    try {
      const next = await cliManageAPI.selectVersion(engine, version);
      setInfo(next);
      notifyAllChanged();
    } catch (reason) {
      setActionError(errorText(reason));
    } finally {
      setBusyVersion(null);
    }
  };

  const confirmDeleteVersion = async () => {
    if (!pendingDelete) return;
    const target = pendingDelete;
    setPendingDelete(null);
    setBusyVersion(target);
    setActionError(null);
    try {
      const next = await cliManageAPI.deleteVersion(engine, target);
      setInfo(next);
      setAvailable((prev) =>
        prev ? { ...prev, installed: prev.installed.filter((v) => v !== target) } : prev,
      );
      notifyAllChanged();
    } catch (reason) {
      setActionError(errorText(reason));
    } finally {
      setBusyVersion(null);
    }
  };

  const toggleAutoUpdate = async (checked: boolean) => {
    setActionError(null);
    try {
      const next = await cliManageAPI.saveLaunchConfig(engine, { autoUpdate: checked });
      setInfo(next);
      notifyCliManageChanged();
    } catch (reason) {
      setActionError(errorText(reason));
    }
  };

  const installedSet = new Set(info?.installedVersions.map((v) => v.version) ?? []);
  const downloadableVersions = (available?.versions ?? []).filter((v) => !installedSet.has(v));
  const busy = busyVersion !== null;

  return (
    <>
      <Dialog open onOpenChange={(next) => (next ? undefined : onClose())}>
        <DialogContent aria-describedby={undefined} size="md">
          <DialogHeader>
            <DialogTitle>
              <span className="inline-flex items-center gap-2">
                <AgentLogo agent={engine} name={name} />
                <span>{name} versions</span>
              </span>
            </DialogTitle>
          </DialogHeader>
          <DialogBody className="grid max-h-[68vh] gap-4 overflow-y-auto pr-1">
            {loading ? (
              <PaneLoading label={`Checking ${name} versions`} inline />
            ) : loadError ? (
              <ErrorState
                inline
                title="Couldn't load versions"
                line={loadError}
                action={{ label: "Try again", onClick: () => void loadInfo() }}
              />
            ) : info ? (
              <>
                {info.installNote ? (
                  <Text size="meta" tone="muted" wrap>
                    {info.installNote}
                  </Text>
                ) : null}

                {progress ? (
                  <div className="grid gap-1.5">
                    <Text size="meta" tone="muted" wrap>
                      {progress.message}
                    </Text>
                    <Progress value={progress.percent} />
                  </div>
                ) : null}

                <FieldError message={actionError} />

                <div className="grid gap-2">
                  <div className="flex items-center justify-between gap-2">
                    <Text size="meta" tone="muted" weight="medium">
                      Active binary
                    </Text>
                    {info.managedSupported ? (
                      <Button
                        type="button"
                        size="sm"
                        variant="quiet"
                        disabled={busy || checkingUpdates}
                        onClick={() => void checkUpdates()}
                      >
                        <RefreshCw />
                        Check for updates
                      </Button>
                    ) : null}
                  </div>
                  <RowGroup>
                    {info.managedSupported ? (
                      <ListRow
                        label="Latest managed"
                        description={
                          available?.latest
                            ? `Follow newest release (v${available.latest})`
                            : "Follow newest managed release"
                        }
                        badge={
                          info.binarySource === "managed" && info.selectedVersion === "latest" ? (
                            <Badge tone="green">Active</Badge>
                          ) : undefined
                        }
                        trailing={
                          <div className="flex items-center gap-1.5">
                            {info.installedVersions.length > 0 &&
                            !(
                              info.binarySource === "managed" && info.selectedVersion === "latest"
                            ) ? (
                              <Button
                                size="sm"
                                variant="secondary"
                                disabled={busy}
                                onClick={() => void selectVersion("latest")}
                              >
                                Use
                              </Button>
                            ) : null}
                            <Button
                              size="sm"
                              variant="primary"
                              disabled={busy}
                              onClick={() => void installVersion("latest")}
                            >
                              {info.installedVersions.length > 0 ? "Update" : "Install"}
                            </Button>
                          </div>
                        }
                      />
                    ) : null}
                    <ListRow
                      label="System PATH"
                      description={info.systemBinaryPath ?? "Not found on PATH"}
                      badge={
                        info.binarySource === "system" ? (
                          <Badge tone="blue">Active</Badge>
                        ) : undefined
                      }
                      trailing={
                        info.systemBinaryPath && info.binarySource !== "system" ? (
                          <Button
                            size="sm"
                            variant="secondary"
                            disabled={busy}
                            onClick={() => void selectVersion("system")}
                          >
                            Use
                          </Button>
                        ) : null
                      }
                    />
                  </RowGroup>
                </div>

                {info.managedSupported ? (
                  <RowGroup>
                    <ListRow
                      label="Auto-download updates"
                      description="Download new managed versions when available"
                      trailing={
                        <Switch
                          aria-label="Auto-download updates"
                          checked={info.autoUpdate}
                          disabled={busy}
                          onCheckedChange={(checked) => void toggleAutoUpdate(checked)}
                        />
                      }
                    />
                  </RowGroup>
                ) : null}

                {info.managedSupported ? (
                  <div className="grid gap-2">
                    <Text size="meta" tone="muted" weight="medium">
                      Installed managed versions
                    </Text>
                    <RowGroup>
                      {info.installedVersions.length === 0 ? (
                        <EmptyState inline line="No managed versions installed yet" />
                      ) : (
                        info.installedVersions.map((item) => {
                          const isPinnedActive = info.binarySource === "managed" && item.active;
                          return (
                            <ListRow
                              key={item.version}
                              label={`v${item.version}`}
                              description={item.binaryPath}
                              badge={
                                isPinnedActive ? <Badge tone="green">Active</Badge> : undefined
                              }
                              trailing={
                                <RowTools>
                                  {!isPinnedActive || info.selectedVersion === "latest" ? (
                                    <Button
                                      size="sm"
                                      variant="secondary"
                                      disabled={busy}
                                      onClick={() => void selectVersion(item.version)}
                                    >
                                      Use
                                    </Button>
                                  ) : null}
                                  <IconButton
                                    label={`Delete v${item.version}`}
                                    disabled={busy}
                                    onClick={() => setPendingDelete(item.version)}
                                  >
                                    <Trash2 />
                                  </IconButton>
                                </RowTools>
                              }
                            />
                          );
                        })
                      )}
                    </RowGroup>
                  </div>
                ) : null}

                {info.managedSupported && downloadableVersions.length > 0 ? (
                  <div className="grid gap-2">
                    <Text size="meta" tone="muted" weight="medium">
                      Available versions
                    </Text>
                    <RowGroup>
                      {downloadableVersions.slice(0, 12).map((ver) => (
                        <ListRow
                          key={ver}
                          label={`v${ver}`}
                          badge={
                            available?.latest === ver ? (
                              <Badge tone="blue">Latest</Badge>
                            ) : undefined
                          }
                          trailing={
                            <Button
                              size="sm"
                              variant="secondary"
                              disabled={busy}
                              onClick={() => void installVersion(ver)}
                            >
                              <Download />
                              Install
                            </Button>
                          }
                        />
                      ))}
                    </RowGroup>
                  </div>
                ) : null}
              </>
            ) : null}
          </DialogBody>
          <DialogFooter>
            <Button variant="primary" onClick={onClose}>
              Done
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <ConfirmDeleteDialog
        open={pendingDelete !== null}
        onOpenChange={(open) => (open ? undefined : setPendingDelete(null))}
        title={pendingDelete ? `Delete ${name} v${pendingDelete}?` : "Delete version?"}
        what="Misty removes only this managed copy. Your sign-ins and chats are kept."
        onConfirm={() => void confirmDeleteVersion()}
      />
    </>
  );
}
