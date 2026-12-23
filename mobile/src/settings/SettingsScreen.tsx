import { Avatar, GroupRow, PageHeader, RowGroup, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Blocks, Brain, ChartNoAxesCombined, MonitorSmartphone } from "lucide-react-native";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useStore } from "@/model/store";
import type { Pages } from "@/shell/pages";

/** The person's account and the app's settings. It lists only what exists, as the desktop's does. */
export function SettingsScreen({ navigation }: NativeStackScreenProps<Pages, "Settings">) {
  const { bottom } = useSafeAreaInsets();
  const online = useStore((state) => state.computers.filter((item) => item.online).length);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Settings" onBack={navigation.goBack} />
      <ScrollView className="flex-1" contentContainerStyle={{ paddingBottom: bottom + 18 }}>
        <View accessible className="flex-row items-center gap-3 px-4 py-4">
          <Avatar id="me" name="You" size="lg" />
          <View className="min-w-0 flex-1">
            <Text oneLine size="page" tone="bright" weight="semibold">Your name</Text>
            <Text oneLine size="meta" tone="muted">you@example.com</Text>
          </View>
        </View>
        <RowGroup>
          <GroupRow label="Devices" icon={MonitorSmartphone} value={`${online} online`} onPress={() => navigation.navigate("Devices")} />
        </RowGroup>
        <View className="h-3" />
        <RowGroup>
          <GroupRow label="Memory" icon={Brain} onPress={() => navigation.navigate("Memory")} />
          <GroupRow label="Skills and MCP servers" icon={Blocks} onPress={() => navigation.navigate("Extensions")} />
          <GroupRow label="Usage" icon={ChartNoAxesCombined} onPress={() => navigation.navigate("Usage")} />
        </RowGroup>
      </ScrollView>
    </View>
  );
}
