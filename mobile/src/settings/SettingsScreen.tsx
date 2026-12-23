import { Avatar, GroupRow, PageHeader, RowGroup, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Volume2 } from "lucide-react-native";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { CallSoundSheet } from "@/calls/CallSoundSheet";
import { useStore } from "@/model/store";
import type { Pages } from "@/shell/pages";
import { settingsPages, type SettingsPageName } from "@/shell/settings_pages";

/** The person's account and the app's settings. It lists only what exists, as the desktop's does. */
export function SettingsScreen({ navigation }: NativeStackScreenProps<Pages, "Settings">) {
  const { bottom } = useSafeAreaInsets();
  const [adjusting, setAdjusting] = useState(false);
  const online = useStore((state) => state.computers.filter((item) => item.online).length);
  const row = (page: SettingsPageName, value?: string) => (
    <GroupRow label={settingsPages[page].label} icon={settingsPages[page].icon} value={value} onPress={() => navigation.navigate(page)} />
  );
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
          {row("Devices", `${online} online`)}
          {row("Notifications")}
          <GroupRow acts label="Calls" icon={Volume2} onPress={() => setAdjusting(true)} />
        </RowGroup>
        <View className="h-3" />
        <RowGroup>
          {row("Memory")}
          {row("Extensions")}
          {row("Usage")}
        </RowGroup>
      </ScrollView>
      <CallSoundSheet open={adjusting} onClose={() => setAdjusting(false)} />
    </View>
  );
}
