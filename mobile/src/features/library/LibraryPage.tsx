import { IconButton, PageHeader } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Plus } from "lucide-react-native";
import { useCallback, useState } from "react";
import { View } from "react-native";
import { useCurrentSpace } from "@/state/chatStore";
import type { Pages } from "@/app/shell/pages";
import { LibraryScreen } from "./LibraryScreen";
import { NewFileSheet } from "./NewFileSheet";

/** The open Space's Library. It has no tab: the search opens it. */
export function LibraryPage({ navigation }: NativeStackScreenProps<Pages, "Library">) {
  const space = useCurrentSpace();
  const [adding, setAdding] = useState(false);
  const add = useCallback(() => setAdding(true), []);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={space?.name ?? "Library"} onBack={navigation.goBack} actions={<IconButton label="Add to the Library" icon={Plus} onPress={add} />} />
      <View className="flex-1"><LibraryScreen key={space?.id} returns={0} onNew={add} /></View>
      <NewFileSheet open={adding} onClose={() => setAdding(false)} onAdded={(id) => navigation.navigate("File", { id })} />
    </View>
  );
}
