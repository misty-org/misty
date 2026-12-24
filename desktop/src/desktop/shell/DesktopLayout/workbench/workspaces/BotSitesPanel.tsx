import { useCallback, useEffect, useState } from "react";
import { Eye, EyeOff, Globe, Hand, Lock, RefreshCw } from "lucide-react";
import {
  ActivitySection,
  Badge,
  Button,
  IconButton,
  Input,
  RowTools,
  Surface,
  Switch,
  Text,
  notify,
} from "@misty/ui";
import { useUserStore } from "@/features/account/core";
import type { StoredBotRecord } from "@/features/sessions";
import {
  captureBotWatchFrame,
  clearBotSiteSignIn,
  listBotSitesLocal,
  openBotSiteSignIn,
  setBotSiteClickAllowed,
  takeOverBotBrowser,
  type BotSiteStatus,
  type BotWatchFrame,
} from "@/native/agent_control";
import { errorText } from "@/shared/lib/format";
import { browserAvailable } from "@/shared/platform/os";

function normalizeOriginInput(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const withScheme = /^https?:\/\//i.test(trimmed) ? trimmed : `https://${trimmed}`;
  try {
    return new URL(withScheme).origin;
  } catch {
    return null;
  }
}

export function BotSitesPanel({
  bot,
  onToggleOpenWeb,
}: {
  bot: StoredBotRecord;
  onToggleOpenWeb?: (enabled: boolean) => Promise<void>;
}) {
  const canUseWebsites = browserAvailable();
  const [sites, setSites] = useState<BotSiteStatus[]>([]);
  const [newOrigin, setNewOrigin] = useState("");
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [watching, setWatching] = useState(false);
  const [takenOver, setTakenOver] = useState(false);
  const [watchFrame, setWatchFrame] = useState<BotWatchFrame | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);

  const activeUserId = useUserStore((state) => state.me?.id || state.accountId || "");
  const accountId =
    (bot.account && bot.account !== "local" ? bot.account : "") || activeUserId || "local";

  const refreshSites = useCallback(async () => {
    if (!canUseWebsites) return;
    setLoadError(null);
    try {
      const localRows = await listBotSitesLocal({ accountId, botId: bot.botId });
      const byOrigin = new Map(localRows.map((row) => [row.origin.toLowerCase(), row]));
      for (const configured of bot.card.sites) {
        const key = configured.origin.toLowerCase();
        if (!byOrigin.has(key)) {
          byOrigin.set(key, {
            origin: configured.origin,
            mode: configured.mode,
            status: "never_signed_in",
            click_allowed: Boolean(configured.click_allowed),
            updated_at: 0,
          });
        }
      }
      setSites([...byOrigin.values()]);
    } catch (err) {
      setLoadError(errorText(err));
    }
  }, [accountId, bot.botId, bot.card.sites, canUseWebsites]);

  useEffect(() => {
    void refreshSites();
  }, [refreshSites]);

  useEffect(() => {
    if (!watching || !canUseWebsites) {
      setWatchFrame(null);
      return;
    }
    let active = true;
    const poll = async () => {
      try {
        const frame = await captureBotWatchFrame({ accountId, botId: bot.botId });
        if (active) setWatchFrame(frame);
      } catch {
        // Keep last frame on transient capture miss.
      }
    };
    void poll();
    const timer = setInterval(() => void poll(), 2_000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, [accountId, bot.botId, canUseWebsites, watching]);

  async function handleAddSite() {
    const origin = normalizeOriginInput(newOrigin);
    if (!origin) {
      notify({ tone: "error", message: "Enter a valid website address such as github.com." });
      return;
    }
    setBusyKey("add");
    try {
      await openBotSiteSignIn({ accountId, botId: bot.botId, origin });
      setNewOrigin("");
      await refreshSites();
      notify({ message: `Opened sign-in window for ${origin}.` });
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusyKey(null);
    }
  }

  async function handleSignInAgain(origin: string) {
    setBusyKey(`signin:${origin}`);
    try {
      await openBotSiteSignIn({ accountId, botId: bot.botId, origin });
      await refreshSites();
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusyKey(null);
    }
  }

  async function handleClearSite(origin: string) {
    setBusyKey(`clear:${origin}`);
    try {
      await clearBotSiteSignIn({ accountId, botId: bot.botId, origin });
      await refreshSites();
      notify({ message: `Cleared sign-in for ${origin}.` });
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusyKey(null);
    }
  }

  async function handleToggleClick(origin: string, clickAllowed: boolean) {
    setBusyKey(`click:${origin}`);
    try {
      await setBotSiteClickAllowed({ accountId, botId: bot.botId, origin, clickAllowed });
      setSites((prev) =>
        prev.map((item) =>
          item.origin === origin ? { ...item, click_allowed: clickAllowed } : item,
        ),
      );
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusyKey(null);
    }
  }

  async function handleTakeOver() {
    setBusyKey("takeover");
    const nextPaused = !takenOver;
    try {
      await takeOverBotBrowser({ accountId, botId: bot.botId, paused: nextPaused });
      setTakenOver(nextPaused);
      notify({
        message: nextPaused
          ? "Paused Bot browser so you can take over."
          : "Handed browser back to this Bot.",
      });
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusyKey(null);
    }
  }

  if (!canUseWebsites) {
    return (
      <ActivitySection title="Websites">
        <Surface
          tone="faint"
          edge="hairline"
          radius="lg"
          data-testid="websites-need-mac-notice"
          className="flex items-start gap-2.5 p-3"
        >
          <Globe aria-hidden="true" />
          <Text size="meta" tone="muted" wrap>
            Websites need a Mac for now.
          </Text>
        </Surface>
      </ActivitySection>
    );
  }

  return (
    <ActivitySection
      title="Websites"
      subject={sites.length > 0 ? String(sites.length) : undefined}
      end={
        <RowTools>
          <IconButton label="Refresh sites" onClick={() => void refreshSites()}>
            <RefreshCw />
          </IconButton>
        </RowTools>
      }
    >
      <div className="flex flex-col gap-3" data-testid="bot-sites-panel">
        {loadError ? (
          <Text size="caption" tone="danger" wrap>
            {loadError}
          </Text>
        ) : null}

        <div className="flex items-center justify-between gap-3">
          <div className="flex min-w-0 flex-col gap-0.5">
            <Text size="control" weight="medium">
              Open web
            </Text>
            <Text size="caption" tone="muted" wrap>
              Signed-out research on public pages
            </Text>
          </div>
          <Switch
            aria-label="Open web signed-out research"
            checked={Boolean(bot.card.open_web_enabled)}
            disabled={!onToggleOpenWeb || busyKey === "openweb"}
            onCheckedChange={(checked) => {
              if (!onToggleOpenWeb) return;
              setBusyKey("openweb");
              void onToggleOpenWeb(checked).finally(() => setBusyKey(null));
            }}
          />
        </div>

        <div className="flex flex-col gap-2">
          <Text size="meta" weight="medium">
            My sites
          </Text>
          <div className="flex items-center gap-2">
            <Input
              aria-label="Add website"
              placeholder="github.com"
              value={newOrigin}
              onChange={(e) => setNewOrigin(e.target.value)}
            />
            <Button
              size="sm"
              variant="secondary"
              disabled={busyKey === "add" || !newOrigin.trim()}
              onClick={() => void handleAddSite()}
            >
              Add site
            </Button>
          </div>

          {sites.length === 0 ? (
            <Text size="meta" tone="muted">
              No signed-in sites added yet.
            </Text>
          ) : (
            sites.map((site) => (
              <Surface
                key={site.origin}
                tone="faint"
                edge="hairline"
                state={site.status === "needs_you" ? "waiting" : undefined}
                radius="lg"
                data-testid={`bot-site-row-${site.origin}`}
                className="flex flex-col gap-2 p-2.5"
              >
                <div className="flex items-center justify-between gap-2">
                  <Text size="meta" weight="medium" className="min-w-0 flex-1">
                    {site.origin}
                  </Text>
                  <Badge
                    tone={
                      site.status === "signed_in"
                        ? "green"
                        : site.status === "needs_you"
                          ? "amber"
                          : undefined
                    }
                    variant={site.status === "never_signed_in" ? "outline" : undefined}
                  >
                    {site.status === "signed_in"
                      ? "Signed in"
                      : site.status === "needs_you"
                        ? "Needs you"
                        : "Not signed in"}
                  </Badge>
                </div>

                <div className="flex items-center justify-between gap-2">
                  <Text size="caption" tone="muted">
                    Allow clicking buttons on this site
                  </Text>
                  <Switch
                    aria-label={`Allow clicking on ${site.origin}`}
                    checked={site.click_allowed}
                    disabled={busyKey === `click:${site.origin}`}
                    onCheckedChange={(checked) => void handleToggleClick(site.origin, checked)}
                  />
                </div>

                <div className="flex items-center justify-between gap-2">
                  <Button
                    size="sm"
                    variant="quiet"
                    disabled={busyKey === `clear:${site.origin}`}
                    onClick={() => void handleClearSite(site.origin)}
                  >
                    Clear
                  </Button>
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={busyKey === `signin:${site.origin}`}
                    onClick={() => void handleSignInAgain(site.origin)}
                  >
                    Sign in again
                  </Button>
                </div>
              </Surface>
            ))
          )}
        </div>

        <Surface tone="faint" edge="hairline" radius="lg" className="flex flex-col gap-2.5 p-3">
          <div className="flex items-center justify-between gap-2">
            <Text size="meta" weight="medium">
              Live watch
            </Text>
            <div className="flex items-center gap-1.5">
              <Button
                size="sm"
                variant="secondary"
                icon={watching ? EyeOff : Eye}
                onClick={() => setWatching((prev) => !prev)}
              >
                {watching ? "Stop watching" : "Watch"}
              </Button>
              <Button
                size="sm"
                variant={takenOver ? "primary" : "secondary"}
                icon={takenOver ? undefined : Hand}
                disabled={busyKey === "takeover"}
                onClick={() => void handleTakeOver()}
              >
                {takenOver ? "Hand back" : "Take over"}
              </Button>
            </div>
          </div>

          {watching ? (
            watchFrame ? (
              watchFrame.is_signin_page ? (
                <Surface
                  tone="card"
                  edge="hairline"
                  radius="md"
                  data-testid="bot-watch-signin-hidden"
                  className="flex items-center gap-2 p-3"
                >
                  <Lock aria-hidden="true" />
                  <Text size="meta" tone="muted" wrap>
                    Sign-in page hidden for privacy. Use Take over to sign in directly.
                  </Text>
                </Surface>
              ) : (
                <div className="flex flex-col gap-1.5" data-testid="bot-watch-frame">
                  <Text size="caption" tone="muted">
                    {watchFrame.title || watchFrame.url}
                  </Text>
                  <img
                    src={`data:image/png;base64,${watchFrame.png_base64}`}
                    alt={watchFrame.title || "Bot browser preview"}
                    className="w-full rounded-md"
                  />
                </div>
              )
            ) : (
              <Text size="caption" tone="muted">
                No active browser tab for this Bot right now.
              </Text>
            )
          ) : null}
        </Surface>
      </div>
    </ActivitySection>
  );
}
