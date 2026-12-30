import { ActionSheet } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { Blocks, Bot, Calendar, Settings, Zap } from "lucide-react-native";
import { goHome } from "./go_home";
import type { PagesNavigation } from "./pages";

/** The person's own pages, which are the same in every Space. */
export function YoursSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  return (
    <ActionSheet
      open={open}
      onClose={onClose}
      title="Yours, in every Space"
      rows={[
        { label: "Bots", icon: Bot, onPress: () => goHome(navigation, "bots") },
        { label: "Automations", icon: Zap, onPress: () => navigation.navigate("Triggers") },
        { label: "Calendar", icon: Calendar, onPress: () => navigation.navigate("Calendar") },
        { label: "Hub", icon: Blocks, onPress: () => navigation.navigate("Hub") },
        { label: "Settings", icon: Settings, onPress: () => navigation.navigate("Settings") },
      ]}
    />
  );
}
