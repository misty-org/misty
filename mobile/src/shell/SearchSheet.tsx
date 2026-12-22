import { BottomSheet, SearchField, Text } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { useState } from "react";
import { View } from "react-native";
import type { PagesNavigation } from "@/shell/pages";
import { useStore } from "@/model/store";
import { ConversationRow } from "@/work/ConversationRow";

export function SearchSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const [query, setQuery] = useState("");
  const conversations = useStore((state) => state.conversations);
  const asked = query.trim().toLowerCase();
  const found = asked ? conversations.filter((item) => item.title.toLowerCase().includes(asked)) : [];
  return (
    <BottomSheet full open={open} onClose={onClose} label="Search">
      <SearchField autoFocus label="Search your work" value={query} onChangeText={setQuery} className="mx-3 mb-2" />
      {found.map((item) => (
        <ConversationRow
          key={item.id}
          conversation={item}
          onPress={() => {
            onClose();
            navigation.navigate("Conversation", { id: item.id });
          }}
        />
      ))}
      {asked && !found.length ? (
        <View className="items-center px-6 pt-8">
          <Text tone="muted">No work matches “{query.trim()}”</Text>
        </View>
      ) : null}
    </BottomSheet>
  );
}
