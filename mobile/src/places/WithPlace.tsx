import { EmptyState, PageHeader } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import type { ReactNode } from "react";
import { View } from "react-native";
import type { PagesNavigation } from "@/shell/pages";
import { usePlaceAt } from "./file_places";
import type { OpenPlace } from "./source";

/** A page about something in one place, or a word about it once that place is gone. */
export function WithPlace({ placeId, title, children }: { placeId: string; title: string; children: (at: OpenPlace) => ReactNode }) {
  const navigation = useNavigation<PagesNavigation>();
  const at = usePlaceAt(placeId);
  if (at) return children(at);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={title} onBack={navigation.goBack} />
      <EmptyState title="This folder isn't in Files any more" />
    </View>
  );
}
