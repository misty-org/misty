import { accountClosingMessage } from "@misty/core/account/accountLimitMessages";
import { Button, GroupRow, Notice, RowGroup, Text, useTabBarRoom } from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { Blocks, Monitor, Settings, Zap } from "lucide-react-native";
import { useEffect, useRef } from "react";
import { ScrollView, View, type ScrollViewInstance } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { showingNames } from "@/features/account/words";
import { PersonAvatar } from "@/features/spaces/chats/PersonAvatar";
import { useAccount, useMe } from "@/state/accountStore";
import { useStore } from "@/state/store";
import type { PagesNavigation } from "@/app/shell/pages";
import { settingsPages } from "@/app/shell/settingsPages";

/** The person, their computers, and the way to everything they set up. */
export function ProfilePage({ returns }: { returns: number }) {
  const navigation = useNavigation<PagesNavigation>();
  const { top } = useSafeAreaInsets();
  const room = useTabBarRoom();
  const scroller = useRef<ScrollViewInstance>(null);
  const me = useMe();
  const status = useAccount((state) => state.status);
  const others = useAccount((state) => state.others.length);
  const computers = useStore((state) => state.computers);
  const online = computers.filter((item) => item.online).length;
  useEffect(() => {
    if (returns) scroller.current?.scrollTo({ y: 0 });
  }, [returns]);
  return (
    <ScrollView ref={scroller} contentContainerStyle={{ paddingTop: top + 20, paddingBottom: room, flexGrow: 1 }} contentContainerClassName="gap-4" className="flex-1">
      <View className="items-center gap-3 px-6 pb-2">
        <PersonAvatar id={me.id} name={me.username} picture={me.picture} outline={me.outline} size="xl" />
        <View className="items-center">
          <Text size="title" tone="bright" weight="semibold" accessibilityRole="header" className="text-center">{me.username}</Text>
          <Text size="meta" tone="muted" className="text-center">{me.email}</Text>
        </View>
        <Button label="Edit profile" onPress={() => navigation.navigate("Profile")} />
      </View>
      {me.deleteAt ? (
        <Notice className="mx-3" message={accountClosingMessage(new Date(me.deleteAt).toISOString())} action={{ label: "Export", onPress: () => navigation.navigate("Profile", { exporting: true }) }} />
      ) : null}
      <RowGroup>
        <GroupRow label={settingsPages.Status.label} icon={settingsPages.Status.icon} value={status.text || showingNames[status.showing]} onPress={() => navigation.navigate("Status")} />
        <GroupRow label={settingsPages.Accounts.label} icon={settingsPages.Accounts.icon} value={others ? `${others + 1}` : undefined} onPress={() => navigation.navigate("Accounts")} />
      </RowGroup>
      <RowGroup>
        <GroupRow label="Devices" icon={Monitor} value={computers.length ? `${online} online` : "None"} onPress={() => navigation.navigate("Computers")} />
        <GroupRow label={settingsPages.Usage.label} icon={settingsPages.Usage.icon} onPress={() => navigation.navigate("Usage")} />
        <GroupRow label="Automations" icon={Zap} onPress={() => navigation.navigate("Triggers")} />
      </RowGroup>
      <RowGroup>
        <GroupRow label="Hub" icon={Blocks} onPress={() => navigation.navigate("Hub")} />
        <GroupRow label="Settings" icon={Settings} onPress={() => navigation.navigate("Settings")} />
      </RowGroup>
    </ScrollView>
  );
}
