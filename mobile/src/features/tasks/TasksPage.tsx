import { IconButton, PageHeader } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Plus } from "lucide-react-native";
import { useCallback, useState } from "react";
import { View } from "react-native";
import { useCurrentSpace } from "@/state/chatStore";
import type { Pages } from "@/app/shell/pages";
import { NewTaskSheet } from "./NewTaskSheet";
import { TasksScreen } from "./TasksScreen";

/** The open Space's tasks. They have no tab: a notification or the search opens them. */
export function TasksPage({ navigation }: NativeStackScreenProps<Pages, "Tasks">) {
  const space = useCurrentSpace();
  const [adding, setAdding] = useState(false);
  const add = useCallback(() => setAdding(true), []);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={space?.name ?? "Tasks"} onBack={navigation.goBack} actions={<IconButton label="New task" icon={Plus} onPress={add} />} />
      <View className="flex-1"><TasksScreen key={space?.id} shown returns={0} onNew={add} /></View>
      <NewTaskSheet open={adding} onClose={() => setAdding(false)} />
    </View>
  );
}
