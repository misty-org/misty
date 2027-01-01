import { useCallback, useEffect, useState } from "react";
import {
  Badge,
  Button,
  MenuItem,
  SettingsRow,
  SettingsSection,
  Switch,
  Text,
  notify,
} from "@misty-ui/desktop";
import type { BotSiteConfig } from "@misty/agent-kit/bots/botCardTypes";
import type { StoredBotRecord } from "@features/agents/sessions";
import {
  clearBotSiteSignIn,
  listBotSitesLocal,
  type BotSiteStatus,
} from "@api/native/agentControl";
import { errorText } from "@shared/lib/format";
import { browserAvailable } from "@shared/platform/os";
import { changeBot } from "./botCards";
import { computerOf, type Computers } from "./useComputers";

const statuses: Record<BotSiteStatus["status"], { label: string; tone?: "green" | "amber" }> = {
  signed_in: { label: "Signed in", tone: "green" },
  needs_you: { label: "Needs you", tone: "amber" },
  never_signed_in: { label: "Not signed in" },
};

/** The websites a Bot may use, and whether it is signed in there on its own computer. */
export function BotSitesPanel({
  bot,
  computers,
  onSignIn,
}: {
  bot: StoredBotRecord;
  computers: Computers;
  onSignIn(origin: string): void;
}) {
  const computer = computerOf(computers, bot.defaultDeviceId);
  const here = computer.here && browserAvailable();
  const [saved, setSaved] = useState<BotSiteStatus[]>([]);
  const [busy, setBusy] = useState(false);
  const { card, botId } = bot;
  const accountId = bot.account || "local";

  const load = useCallback(async () => {
    if (here) setSaved(await listBotSitesLocal({ accountId, botId }));
  }, [accountId, botId, here]);
  useEffect(() => {
    const read = () => void load().catch(() => undefined);
    read();
    window.addEventListener("focus", read);
    return () => window.removeEventListener("focus", read);
  }, [load, card.sites]);

  const run = (work: () => Promise<unknown>) => {
    setBusy(true);
    void work()
      .catch((error: unknown) => notify({ tone: "error", message: errorText(error) }))
      .finally(() => setBusy(false));
  };
  const saveSites = (sites: BotSiteConfig[]) => run(() => changeBot(botId, { card: { sites } }));

  return (
    <div className="flex flex-col gap-4" data-testid="bot-sites-panel">
      <SettingsSection>
        <SettingsRow label="Read public websites" description="Without signing in anywhere">
          <Switch
            aria-label="Read public websites"
            checked={card.open_web_enabled}
            disabled={busy}
            onCheckedChange={(on) =>
              run(() => changeBot(botId, { card: { open_web_enabled: on } }))
            }
          />
        </SettingsRow>
      </SettingsSection>

      <SettingsSection
        title="Signed-in websites"
        description={
          card.sites.length ? undefined : `${bot.name} asks the first time it needs a website.`
        }
      >
        {card.sites.map((site) => {
          const status =
            saved.find((item) => item.origin.toLowerCase() === site.origin.toLowerCase())?.status ??
            "never_signed_in";
          return (
            <SettingsRow
              key={site.origin}
              label={site.label || site.origin}
              data-testid={`bot-site-row-${site.origin}`}
              menu={
                <>
                  {here ? (
                    <MenuItem
                      label="Sign out"
                      onSelect={() =>
                        run(async () => {
                          await clearBotSiteSignIn({ accountId, botId, origin: site.origin });
                          await load();
                        })
                      }
                    />
                  ) : null}
                  <MenuItem
                    label={site.click_allowed ? "Only let it read" : "Let it click and type"}
                    onSelect={() =>
                      saveSites(
                        card.sites.map((item) =>
                          item.origin === site.origin
                            ? { ...item, click_allowed: !site.click_allowed }
                            : item,
                        ),
                      )
                    }
                  />
                  <MenuItem
                    label="Remove"
                    danger
                    onSelect={() =>
                      saveSites(card.sites.filter((item) => item.origin !== site.origin))
                    }
                  />
                </>
              }
            >
              <div className="flex items-center gap-2">
                <Badge variant="outline">{site.click_allowed ? "Clicks" : "Reads"}</Badge>
                {here ? (
                  status === "signed_in" ? (
                    <Badge tone={statuses[status].tone}>{statuses[status].label}</Badge>
                  ) : (
                    <Button size="sm" disabled={busy} onClick={() => onSignIn(site.origin)}>
                      Sign in
                    </Button>
                  )
                ) : null}
              </div>
            </SettingsRow>
          );
        })}
      </SettingsSection>
      {here ? null : (
        <Text size="meta" tone="muted" wrap>
          {computer.here
            ? "Websites need a Mac for now."
            : `Sign-ins are kept on ${computer.name || "its computer"}. Open Misty there to change them.`}
        </Text>
      )}
    </div>
  );
}
