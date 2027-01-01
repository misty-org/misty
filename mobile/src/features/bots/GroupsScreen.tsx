import {
  EmptyState,
  GroupRow,
  IconButton,
  Notice,
  PageHeader,
  PaneLoading,
  RowGroup,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Plus, Users } from "lucide-react-native";
import { useState } from "react";
import { RefreshControl, ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useBots } from "@/state/botStore";
import { useLoaded } from "@/state/loaded";
import { useOnScreen } from "@/state/onScreen";
import type { Pages } from "@/app/shell/pages";
import { GroupSheet } from "./GroupSheet";
import { useBotName } from "./names";

/** Groups of my own Bots, which I can talk to together. */
export function GroupsScreen({ navigation }: NativeStackScreenProps<Pages, "BotGroups">) {
  const { bottom } = useSafeAreaInsets();
  const groups = useBots((state) => state.groups);
  const nameOfBot = useBotName();
  const [adding, setAdding] = useState(false);
  useOnScreen("bot_groups", "all");
  const { problem, loading, reload } = useLoaded("groups", () => useBots.getState().loadGroups());
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title="Bot groups"
        onBack={navigation.goBack}
        actions={<IconButton label="New Bot group" icon={Plus} onPress={() => setAdding(true)} />}
      />
      {problem ? (
        <Notice
          tone="error"
          message={problem}
          action={{ label: "Try again", onPress: reload }}
          className="mx-3 mb-2"
        />
      ) : null}
      {groups.length ? (
        <ScrollView
          className="flex-1"
          contentContainerStyle={{ paddingBottom: bottom + 18 }}
          refreshControl={<RefreshControl refreshing={loading} onRefresh={reload} />}
        >
          <RowGroup note="Only you see these.">
            {groups.map((group) => (
              <GroupRow
                key={group.id}
                icon={Users}
                label={group.name}
                line={group.bot_ids.map(nameOfBot).join(", ")}
                lines={2}
                onPress={() => navigation.navigate("BotGroup", { id: group.id })}
              />
            ))}
          </RowGroup>
        </ScrollView>
      ) : loading ? (
        <PaneLoading label="Opening Bot groups" />
      ) : problem ? null : (
        <EmptyState
          title="No Bot groups yet"
          line="Put 2 to 10 of your own Bots together, then talk to them in one place."
          action={{ label: "New Bot group", onPress: () => setAdding(true) }}
        />
      )}
      <GroupSheet
        open={adding}
        onClose={() => setAdding(false)}
        onSaved={(group) => navigation.navigate("BotGroup", { id: group.id })}
      />
    </View>
  );
}
