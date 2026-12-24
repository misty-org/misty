import { ENGINE_NAMES, OFFERED_ENGINES } from "@misty/work/engines/engine_names";
import { extensionPlace, kindLabel, verdictBadges } from "@misty/work/extensions/extension_items";
import type { ExtensionChange } from "@misty/work/extensions/extension_requests";
import { askApp } from "@misty/work/host/app_requests";
import { Badge, Button, ConfirmSheet, EmptyState, GroupRow, Mark, Notice, RowGroup, SectionHeading, SwitchRow, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useIsFocused } from "@react-navigation/native";
import { useEffect, useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { askAgain, useAsked, useDoing } from "@/model/asked";
import { useStore } from "@/model/store";
import { AskedPage } from "@/repository/AskedPage";
import type { Pages } from "@/shell/pages";
import { ExtensionMark } from "./ExtensionsScreen";

/** One skill or MCP server: what it is, and which agents and Bots on its computer may use it. */
export function ExtensionScreen({ route, navigation }: NativeStackScreenProps<Pages, "Extension">) {
  const { computerId, id } = route.params;
  const computer = useStore((state) => state.computers.find((item) => item.id === computerId));
  const asked = useAsked(computerId, "extensions.list", {});
  const { doing, problem, run } = useDoing();
  const [removing, setRemoving] = useState(false);
  const { bottom } = useSafeAreaInsets();
  const item = asked.answer?.items.find((each) => each.id === id);
  const change = async (what: ExtensionChange) => {
    await askApp(computerId, "extensions.change", { id, change: what });
    await askAgain(computerId, "extensions.list", {});
  };
  const does = (name: string, what: ExtensionChange) => void run(name, () => change(what));
  const busy = Boolean(doing);
  // Someone finishes the sign-in at the computer, and nothing tells this phone when.
  const focused = useIsFocused();
  const waiting = focused && Boolean(item?.signIn?.waiting);
  useEffect(() => {
    if (!waiting) return;
    const timer = setInterval(() => void askAgain(computerId, "extensions.list", {}), 4000);
    return () => clearInterval(timer);
  }, [computerId, waiting]);
  const computerName = computer?.name ?? "that computer";
  const remove = item?.connected ? "Disconnect" : "Uninstall";
  return (
    <AskedPage title={item?.name ?? "Extension"} line={computer?.name} onBack={navigation.goBack} label="Reading this extension" computer={computer} nowhere="This computer isn’t yours anymore" asked={asked} problem={problem}>
      {({ bots }) => {
        if (!item) return <EmptyState title="That computer doesn’t have this anymore" />;
        const place = extensionPlace(item);
        const blocked = item.securityVerdict === "blocked";
        const verdict = item.securityVerdict && verdictBadges[item.securityVerdict];
        const signsIn = !item.installed && Boolean(item.url);
        return (
          <ScrollView className="flex-1" contentContainerClassName="gap-3 pt-3" contentContainerStyle={{ paddingBottom: bottom + 18 }}>
            <View className="flex-row items-center gap-3 px-4">
              <ExtensionMark item={item} />
              <Text tone="muted" className="min-w-0 flex-1">{item.description}</Text>
            </View>
            {item.hasUpdate ? (
              <View className="px-3"><Button size="lg" variant="primary" label={`Update${item.updateCommitSha ? ` (${item.updateCommitSha.slice(0, 7)})` : ""}`} busy={doing === "update"} disabled={busy} onPress={() => does("update", { updated: true })} /></View>
            ) : null}
            {signsIn ? (
              <View className="gap-2 px-3">
                {item.signIn?.problem ? <Notice tone="error" message={item.signIn.problem} /> : null}
                <Notice
                  message={
                    item.signIn?.waiting
                      ? `The sign-in is open in the browser on ${computerName}. Finish it there and this page updates.`
                      : `You sign in on ${computerName}, and the sign-in stays there. This opens its page in that computer’s browser.`
                  }
                />
                <Button
                  size="lg"
                  variant={item.signIn?.waiting ? "secondary" : "primary"}
                  label={blocked ? "Blocked" : item.signIn?.waiting ? "Open it again" : `Sign in on ${computerName}`}
                  busy={doing === "connect"}
                  disabled={busy || blocked}
                  onPress={() => does("connect", { installed: true })}
                />
              </View>
            ) : item.installed ? null : (
              <View className="px-3"><Button size="lg" variant="primary" label={blocked ? "Blocked" : "Install"} busy={doing === "install"} disabled={busy || blocked} onPress={() => does("install", { installed: true })} /></View>
            )}
            <RowGroup>
              <GroupRow label="Type" value={kindLabel(item.kind)} />
              {item.version ? <GroupRow label="Version" value={item.version} /> : null}
              <GroupRow label="Source" value={item.source} />
              {verdict ? <GroupRow label="Scan" end={<Badge tone={verdict.tone} label={verdict.label} />} /> : null}
              {place ? <GroupRow label={place.label} line={place.value} /> : null}
            </RowGroup>
            {item.config ? (
              <RowGroup note={item.config.readonly ?? "This changes the agent’s own settings on that computer."}>
                <SwitchRow label="Turned on" on={item.config.on} disabled={busy || Boolean(item.config.readonly)} onChange={(on) => does("config", { config: on })} />
              </RowGroup>
            ) : null}
            {item.installed ? (
              <View>
                <SectionHeading title="Agents that can use it" />
                <RowGroup>
                  {OFFERED_ENGINES.map((engine) => (
                    <SwitchRow
                      key={engine}
                      face={<Mark of={`engine:${engine}`} />}
                      label={ENGINE_NAMES[engine]}
                      on={item.enabledEngines.includes(engine)}
                      disabled={busy}
                      onChange={(on) => does(engine, { engine, on })}
                    />
                  ))}
                </RowGroup>
              </View>
            ) : null}
            {item.installed && bots.length ? (
              <View>
                <SectionHeading title="Bots that can use it" />
                <RowGroup note="With none of them on, every Bot can use it.">
                  {bots.map((bot) => (
                    <SwitchRow key={bot.id} label={bot.name} on={item.enabledBots.includes(bot.id)} disabled={busy} onChange={(on) => does(bot.id, { bot: bot.id, on })} />
                  ))}
                </RowGroup>
              </View>
            ) : null}
            {item.removable ? (
              <RowGroup>
                <GroupRow label={remove} danger acts disabled={busy} onPress={() => setRemoving(true)} />
              </RowGroup>
            ) : null}
            <ConfirmSheet
              open={removing}
              onClose={() => setRemoving(false)}
              title={`${remove} ${item.name}?`}
              body={item.connected ? `${computer?.name ?? "That computer"} signs out of it, and agents there can’t use it.` : `Agents on ${computer?.name ?? "that computer"} can’t use it anymore. You can install it again.`}
              confirm={remove}
              danger
              onConfirm={() => change({ installed: false })}
            />
          </ScrollView>
        );
      }}
    </AskedPage>
  );
}
