import type { BotSiteConfig, SignedBotRecord } from "@misty/agent-kit/bots/botCardTypes";
import { ActionSheet, Badge, Button, GroupRow, RowGroup } from "@misty-ui/mobile";
import { Globe, MousePointerClick, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { useBots, type BotChange } from "@/state/botStore";
import { saveBot } from "./botChanges";
import { Quiet, Section } from "./parts";
import { WatchCard } from "./WatchCard";

/** The websites a Bot may use. It asks for each the first time it needs it, so here they are only taken away. */
export function SitesPart({ bot }: { bot: SignedBotRecord }) {
  const [held, setHeld] = useState<BotSiteConfig>();
  const [open, setOpen] = useState(false);
  const jobs = useBots((state) => state.jobsByBot[bot.id]);
  const running = jobs?.find((job) => job.state === "running" || job.state === "waiting");
  const { sites, open_web_enabled: openWeb, allowed_network_hosts: hosts } = bot.card;
  const save = (change: BotChange, message: string) => void saveBot(bot, change, message);
  return (
    <>
      {openWeb ? (
        <RowGroup>
          <GroupRow
            icon={Globe}
            label="Open web"
            line="Signed-out research on public pages"
            end={
              <Button
                size="sm"
                label="Turn off"
                onPress={() =>
                  save({ card: { open_web_enabled: false } }, "The open web is off again")
                }
              />
            }
          />
        </RowGroup>
      ) : null}
      <Section title="Websites" count={sites.length}>
        {sites.length ? (
          <RowGroup note="Sign in to these on the computer the Bot runs on. Sign-ins never leave that computer.">
            {sites.map((site) => {
              const may = site.click_allowed ? "May click" : "Looks only";
              return (
                <GroupRow
                  key={site.origin}
                  acts
                  label={site.label || site.origin}
                  line={site.origin}
                  end={<Badge label={may} tone={site.click_allowed ? "amber" : undefined} />}
                  spoken={may}
                  onPress={() => {
                    setHeld(site);
                    setOpen(true);
                  }}
                />
              );
            })}
          </RowGroup>
        ) : (
          <Quiet>None yet. It asks the first time it needs one.</Quiet>
        )}
      </Section>
      {hosts.length ? (
        <Section title="Addresses its commands may reach" count={hosts.length}>
          <RowGroup>
            {hosts.map((host) => (
              <GroupRow
                key={host}
                label={host}
                end={
                  <Button
                    size="sm"
                    label="Remove"
                    onPress={() =>
                      save(
                        { card: { allowed_network_hosts: hosts.filter((item) => item !== host) } },
                        `Took ${host} away`,
                      )
                    }
                  />
                }
              />
            ))}
          </RowGroup>
        </Section>
      ) : null}
      <Section title="Live watch">
        <WatchCard botId={bot.id} deviceId={running?.device_id || bot.default_device_id || ""} />
      </Section>
      <ActionSheet
        open={open}
        onClose={() => setOpen(false)}
        label={held?.label || held?.origin || "Website"}
        rows={
          held
            ? [
                ...(held.click_allowed
                  ? [
                      {
                        label: "Only let it look",
                        icon: MousePointerClick,
                        onPress: () =>
                          save(
                            {
                              card: {
                                sites: sites.map((site) =>
                                  site.origin === held.origin
                                    ? { ...site, click_allowed: false }
                                    : site,
                                ),
                              },
                            },
                            `It only looks at ${held.label || held.origin}`,
                          ),
                      },
                    ]
                  : []),
                {
                  label: "Remove",
                  icon: Trash2,
                  danger: true,
                  onPress: () =>
                    save(
                      { card: { sites: sites.filter((site) => site.origin !== held.origin) } },
                      "Took the website away",
                    ),
                },
              ]
            : []
        }
      />
    </>
  );
}
