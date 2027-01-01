import { EmptyState, PageTitle } from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { View } from "react-native";
import type { PagesNavigation } from "@/app/shell/pages";

/** Build, on a phone that none of the person's computers has confirmed yet. */
export function ConnectFirst() {
  const navigation = useNavigation<PagesNavigation>();
  return (
    <View className="flex-1">
      <PageTitle title="Build" />
      <EmptyState
        title="Connect your computer"
        line="Your agents work there. Scan its QR code to see and steer them from here."
        action={{ label: "Connect", onPress: () => navigation.navigate("ConfirmPhone") }}
      />
    </View>
  );
}
