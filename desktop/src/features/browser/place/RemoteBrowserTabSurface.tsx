import { useEffect, useState } from "react";
import {
  ArrowLeft,
  ArrowRight,
  ExternalLink,
  Globe,
  Lock,
  MonitorSmartphone,
  RefreshCw,
  X,
} from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  IconButton,
  Input,
  ListRow,
  PaneLoading,
  Text,
  notify,
} from "@misty-ui/desktop";
import { newTab } from "./browserActions";
import {
  requestRemoteBrowserFrame,
  sendRemoteBrowserAction,
  useOtherComputerBrowserTabs,
  type RemoteBrowserFrame,
  type RemoteBrowserTabRecord,
} from "./remoteBrowserTabs";

export function RemoteBrowserTabsDialog({ open, onClose }: { open: boolean; onClose(): void }) {
  const { tabs, active, loading, error, otherOnlineHosts, setActive, refresh } =
    useOtherComputerBrowserTabs();
  const [frame, setFrame] = useState<RemoteBrowserFrame | null>(null);
  const [urlDraft, setUrlDraft] = useState("");
  const [confirmContinue, setConfirmContinue] = useState<RemoteBrowserTabRecord | null>(null);
  const [acting, setActing] = useState(false);

  useEffect(() => {
    if (open) void refresh();
  }, [open, refresh]);

  useEffect(() => {
    if (!open || !active) {
      setFrame(null);
      return;
    }
    setUrlDraft(active.url);
    let live = true;
    const poll = () => {
      void requestRemoteBrowserFrame(active.deviceId, active.tabId).then((next) => {
        if (live && next) setFrame(next);
      });
    };
    poll();
    const timer = window.setInterval(poll, 2000);
    return () => {
      live = false;
      window.clearInterval(timer);
    };
  }, [active, open]);

  const act = async (
    action: "back" | "forward" | "reload" | "navigate",
    payload?: { url?: string },
  ) => {
    if (!active || acting) return;
    setActing(true);
    try {
      await sendRemoteBrowserAction(active.deviceId, active.tabId, action, payload);
      const next = await requestRemoteBrowserFrame(active.deviceId, active.tabId);
      if (next) setFrame(next);
    } catch (cause) {
      notify({
        tone: "error",
        message: cause instanceof Error ? cause.message : String(cause),
      });
    } finally {
      setActing(false);
    }
  };

  const continueHere = (tab: RemoteBrowserTabRecord) => {
    setConfirmContinue(null);
    newTab(tab.url);
    notify({ message: `Opened ${tab.title} on this computer.` });
    setActive(null);
    onClose();
  };

  const imageSrc = frame?.dataUrl
    ? frame.dataUrl
    : frame?.pngBase64
      ? `data:image/png;base64,${frame.pngBase64}`
      : null;

  return (
    <>
      <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
        <DialogContent size="lg">
          <DialogHeader>
            <DialogTitle>Browser tabs on other computers</DialogTitle>
          </DialogHeader>
          <DialogBody>
            <div className="flex flex-col gap-3">
              <div className="flex items-center justify-between gap-2">
                <Text size="meta" tone="muted" wrap>
                  Watch and control non-private tabs open on your other paired computers, or reload
                  one here. Private tabs and sign-ins are never shared.
                </Text>
                <IconButton
                  label="Refresh remote tabs"
                  disabled={loading}
                  onClick={() => void refresh()}
                >
                  <RefreshCw className={loading ? "animate-spin" : undefined} />
                </IconButton>
              </div>

              {error ? (
                <Text size="caption" className="text-tone-red" wrap>
                  {error}
                </Text>
              ) : null}

              {active ? (
                <div className="flex flex-col gap-2 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] p-3">
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex min-w-0 items-center gap-2">
                      <Badge tone="blue">{active.deviceName}</Badge>
                      <Text size="meta" weight="medium">
                        {frame?.title || active.title}
                      </Text>
                    </div>
                    <div className="flex shrink-0 items-center gap-1.5">
                      <Button
                        variant="primary"
                        size="sm"
                        icon={ExternalLink}
                        onClick={() => setConfirmContinue(active)}
                      >
                        Continue here
                      </Button>
                      <IconButton label="Back to list" onClick={() => setActive(null)}>
                        <X />
                      </IconButton>
                    </div>
                  </div>
                  <div className="flex items-center gap-1.5">
                    <IconButton
                      label="Remote back"
                      disabled={acting}
                      onClick={() => void act("back")}
                    >
                      <ArrowLeft />
                    </IconButton>
                    <IconButton
                      label="Remote forward"
                      disabled={acting}
                      onClick={() => void act("forward")}
                    >
                      <ArrowRight />
                    </IconButton>
                    <IconButton
                      label="Remote reload"
                      disabled={acting}
                      onClick={() => void act("reload")}
                    >
                      <RefreshCw />
                    </IconButton>
                    <form
                      className="flex flex-1 items-center gap-1.5"
                      onSubmit={(e) => {
                        e.preventDefault();
                        if (urlDraft.trim()) void act("navigate", { url: urlDraft.trim() });
                      }}
                    >
                      <Input
                        value={urlDraft}
                        aria-label="Remote tab address"
                        disabled={acting}
                        onChange={(e) => setUrlDraft(e.target.value)}
                      />
                    </form>
                  </div>
                  <div className="flex min-h-56 items-center justify-center overflow-hidden rounded-[var(--radius-sm)] bg-surface-subtle">
                    {frame?.isSigninPage ? (
                      <EmptyState
                        icon={Lock}
                        title="Sign-in page hidden"
                        line="Sign-in pages on another computer are never pictured. Use Continue here to sign in locally."
                      />
                    ) : imageSrc ? (
                      <img
                        src={imageSrc}
                        alt={active.title}
                        className="max-h-96 w-full object-contain"
                      />
                    ) : (
                      <div className="flex flex-col items-center gap-2 p-6 text-center">
                        <Text bare tone="muted" className="flex">
                          <Globe aria-hidden="true" />
                        </Text>
                        <Text size="meta" tone="muted" wrap>
                          {active.url}
                        </Text>
                        <Text size="caption" tone="muted" wrap>
                          Waiting for a live frame from {active.deviceName}, or click Continue here
                          to open this page natively on this computer.
                        </Text>
                      </div>
                    )}
                  </div>
                </div>
              ) : loading && tabs.length === 0 ? (
                <PaneLoading label="Checking your paired computers" />
              ) : tabs.length === 0 ? (
                <EmptyState
                  icon={MonitorSmartphone}
                  title={
                    otherOnlineHosts.length === 0
                      ? "No other paired computers are online"
                      : "No open browser tabs on other computers"
                  }
                  line={
                    otherOnlineHosts.length === 0
                      ? "Confirm another computer in Hub › Devices to watch or continue its tabs here."
                      : `Checked ${otherOnlineHosts.map((h) => h.name).join(", ")}.`
                  }
                />
              ) : (
                <div className="flex max-h-80 flex-col gap-1 overflow-y-auto">
                  {tabs.map((item) => (
                    <ListRow
                      key={`${item.deviceId}:${item.tabId}`}
                      leading={Globe}
                      label={item.title}
                      description={`${item.deviceName}, ${item.url}`}
                      onOpen={() => setActive(item)}
                      trailing={
                        <Button
                          variant="secondary"
                          size="sm"
                          onClick={(event) => {
                            event.stopPropagation();
                            setConfirmContinue(item);
                          }}
                        >
                          Continue here
                        </Button>
                      }
                    />
                  ))}
                </div>
              )}
            </div>
          </DialogBody>
          <DialogFooter>
            <Button variant="primary" onClick={onClose}>
              Close
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog
        open={Boolean(confirmContinue)}
        onOpenChange={(next) => !next && setConfirmContinue(null)}
      >
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>Continue here?</DialogTitle>
          </DialogHeader>
          <DialogBody>
            <Text size="meta" tone="muted" wrap>
              The page reloads natively in your browser on this computer and stays here. Unsaved
              form input on {confirmContinue?.deviceName} won’t carry over.
            </Text>
          </DialogBody>
          <DialogFooter>
            <Button variant="secondary" onClick={() => setConfirmContinue(null)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              onClick={() => confirmContinue && continueHere(confirmContinue)}
            >
              Reload and continue
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
