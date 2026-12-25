import { afterSheet, EmptyState, Icon, IconButton, NavRow, PageHeader, Text } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { Images, Plus } from "lucide-react-native";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import type { PagesNavigation } from "@/shell/pages";
import { phoneWord } from "@/shell/this_phone";
import { AlbumNameSheet } from "./AlbumSheet";
import { countText } from "./file_words";
import { useKept } from "./kept_items";

/** The albums that were made on this phone, with pictures and videos from any place. */
export function AlbumsScreen() {
  const navigation = useNavigation<PagesNavigation>();
  const { bottom } = useSafeAreaInsets();
  const albums = useKept((state) => state.albums);
  const [naming, setNaming] = useState(false);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Albums" onBack={navigation.goBack} actions={<IconButton label="New album" icon={Plus} onPress={() => setNaming(true)} />} />
      <ScrollView className="flex-1" contentContainerStyle={{ flexGrow: 1, paddingTop: 9, paddingBottom: bottom + 18 }}>
        {albums.length ? (
          <>
            {albums.map(({ id, name, items }) => (
              <NavRow
                key={id}
                mark={<Icon icon={Images} color="cream-muted" />}
                label={name}
                hint={countText(items.length)}
                end={<Text size="meta" tone="muted" className="tabular-nums">{items.length.toLocaleString()}</Text>}
                onPress={() => navigation.navigate("FilesKept", { what: "album", key: id })}
              />
            ))}
            <Text size="meta" tone="muted" className="px-4 pt-2">Albums stay on this {phoneWord}. The files in them stay where they are.</Text>
          </>
        ) : (
          <EmptyState title="No albums yet" line="Put pictures and videos from any of your places together. The files stay where they are." action={{ label: "New album", onPress: () => setNaming(true) }} />
        )}
      </ScrollView>
      <AlbumNameSheet open={naming} onClose={() => setNaming(false)} onNamed={(id) => afterSheet(() => navigation.navigate("FilesKept", { what: "album", key: id }))} />
    </View>
  );
}
