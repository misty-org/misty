import { GroupRow, PageHeader, RowGroup } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Monitor } from "lucide-react-native";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useStore } from "@/model/store";
import type { Pages } from "@/shell/pages";

/** The computers whose work shows up on this phone. */
export function DevicesScreen({ navigation }: NativeStackScreenProps<Pages, "Devices">) {
  const { bottom } = useSafeAreaInsets();
  const computers = useStore((state) => state.computers);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Devices" onBack={navigation.goBack} />
      <ScrollView className="flex-1" contentContainerStyle={{ paddingTop: 13.5, paddingBottom: bottom + 18 }}>
        <RowGroup>
          {computers.map((item) => (
            <GroupRow
              key={item.id}
              label={item.name}
              icon={Monitor}
              tone={item.online ? "done" : "muted"}
              value={item.online ? "Online" : `Last seen ${item.lastSeen ?? "a while ago"}`}
            />
          ))}
        </RowGroup>
      </ScrollView>
    </View>
  );
}
