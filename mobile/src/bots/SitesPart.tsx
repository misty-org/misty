import type { BotSiteConfig, SignedBotRecord } from "@misty/work/bots/bot_card_types";
import { parseSiteOrigins } from "@misty/work/bots/bot_card_words";
import { ActionSheet, Badge, Button, Field, GroupRow, Notice, RowGroup, SwitchRow } from "@misty/ui-native";
import { Globe, MousePointerClick, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useBots } from "@/model/bot_store";
import { Quiet, Section } from "./parts";
import { WatchCard } from "./WatchCard";

/** The websites a Bot may use. They are on its signed card, so each change is confirmed. */
export function SitesPart({ bot }: { bot: SignedBotRecord }) {
  const [address, setAddress] = useState("");
  const [held, setHeld] = useState<BotSiteConfig>();
  const { doing, problem, setProblem, run } = useDoing();
  const jobs = useBots((state) => state.jobsByBot[bot.id]);
  const running = jobs?.find((job) => job.state === "running" || job.state === "waiting");
  const { sites } = bot.card;
  const save = (name: string, next: Parameters<ReturnType<typeof useBots.getState>["changeCard"]>[1]) => run(name, () => useBots.getState().changeCard(bot, next));

  const add = () => {
    const [site] = parseSiteOrigins(address);
    if (!site) return setProblem("Enter a valid website address such as github.com.");
    if (sites.some((item) => item.origin.toLowerCase() === site.origin)) return setProblem(`${site.label} is already on the list.`);
    void save("add", { sites: [...sites, site] }).then((saved) => saved && setAddress(""));
  };

  return (
    <>
      {problem ? <Notice tone="error" message={problem} action={{ label: "Dismiss", onPress: () => setProblem(undefined) }} className="mx-3" /> : null}
      <RowGroup>
        <SwitchRow icon={Globe} label="Open web" line="Signed-out research on public pages" on={bot.card.open_web_enabled} disabled={Boolean(doing)} onChange={(open_web_enabled) => void save("open web", { open_web_enabled })} />
      </RowGroup>
      <Section title="My sites" count={sites.length}>
        {sites.length ? (
          <RowGroup note="Sign in to these on the computer that runs the Bot, on its Sites page there. Sign-ins never leave that computer.">
            {sites.map((site) => (
              <GroupRow key={site.origin} label={site.label || site.origin} line={site.origin} end={<Badge label={site.click_allowed ? "May click" : "Looks only"} tone={site.click_allowed ? "amber" : undefined} />} spoken={site.click_allowed ? "May click" : "Looks only"} acts disabled={Boolean(doing)} onPress={() => setHeld(site)} />
            ))}
          </RowGroup>
        ) : (
          <Quiet>No sites added yet.</Quiet>
        )}
        <View className="gap-2 px-3 pt-2">
          <Field label="Add a website" placeholder="github.com" value={address} autoCapitalize="none" autoCorrect={false} keyboardType="url" returnKeyType="done" onChangeText={setAddress} onSubmitEditing={add} />
          <Button label="Add site" busy={doing === "add"} disabled={!address.trim() || Boolean(doing)} className="self-end" onPress={add} />
        </View>
      </Section>
      <Section title="Live watch"><WatchCard botId={bot.id} deviceId={running?.device_id || bot.default_device_id || ""} /></Section>
      <ActionSheet
        open={Boolean(held)}
        onClose={() => setHeld(undefined)}
        label={held?.label || held?.origin || "Website"}
        rows={
          held
            ? [
                {
                  label: held.click_allowed ? "Only let it look" : "Allow clicking buttons on this site",
                  icon: MousePointerClick,
                  onPress: () => void save("click", { sites: sites.map((site) => (site.origin === held.origin ? { ...site, click_allowed: !held.click_allowed } : site)) }),
                },
                { label: "Remove site", icon: Trash2, danger: true, onPress: () => void save("remove", { sites: sites.filter((site) => site.origin !== held.origin) }) },
              ]
            : []
        }
      />
    </>
  );
}
