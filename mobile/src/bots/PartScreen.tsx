import { EmptyState, FormBody, IconButton, PageHeader } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { RefreshCw } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useBots, useBotSync } from "@/model/bot_store";
import type { Pages } from "@/shell/pages";
import { AuditPart } from "./AuditPart";
import { AutomationsPart } from "./AutomationsPart";
import { ExchangesPart } from "./ExchangesPart";
import { SitesPart } from "./SitesPart";

const titles = { sites: "Websites", automations: "Schedules", exchanges: "With my other Bots", audit: "Log" } as const;

/** One side of a Bot on a page of its own: its websites, schedules, work with other Bots or log. */
export function PartScreen({ route, navigation }: NativeStackScreenProps<Pages, "BotPart">) {
  const { id, part } = route.params;
  const { bottom } = useSafeAreaInsets();
  useBotSync(id);
  const bot = useBots((state) => state.bots.find((item) => item.id === id));
  // Counts up to ask again for what only this page loads.
  const [turn, setTurn] = useState(0);
  const refresh = () => {
    setTurn(turn + 1);
    void useBots.getState().loadBotDetails(id);
  };
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={titles[part]} line={bot?.name} onBack={navigation.goBack} actions={bot ? <IconButton label="Refresh" icon={RefreshCw} onPress={refresh} /> : undefined} />
      {!bot ? (
        <EmptyState title="This Bot was deleted" />
      ) : (
        <FormBody contentStyle={{ paddingTop: 9, paddingBottom: bottom + 18, gap: 18 }}>
          {part === "sites" ? <SitesPart bot={bot} /> : null}
          {part === "automations" ? <AutomationsPart bot={bot} navigation={navigation} turn={turn} /> : null}
          {part === "exchanges" ? <ExchangesPart bot={bot} /> : null}
          {part === "audit" ? <AuditPart botId={bot.id} turn={turn} /> : null}
        </FormBody>
      )}
    </View>
  );
}
