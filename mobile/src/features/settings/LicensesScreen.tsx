import {
  Button,
  EmptyState,
  GroupRow,
  PageHeader,
  PaneLoading,
  SearchField,
  Text,
  keyboardDismissMode,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Asset } from "expo-asset";
import { File } from "expo-file-system";
import { ExternalLink } from "lucide-react-native";
import { useCallback, useMemo, useState } from "react";
import { FlatList, Linking, ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useLoad } from "@/features/account/useAttempt";
import type { Pages } from "@/app/shell/pages";

type License = {
  name: string;
  version: string | null;
  license: string;
  sourceUrl: string | null;
  /** Where its words are in `texts`. */ text: number;
};
type Licenses = { entries: License[]; texts: string[] };

let read: Licenses | undefined;
/** `npm run licenses` writes them from the packages the app is made with. */
async function readLicenses() {
  if (read) return read;
  const { localUri } = await Asset.fromModule(
    require("../../../assets/licenses.json.txt"),
  ).downloadAsync();
  if (!localUri) throw new Error("Could not read the bundled notices.");
  return (read = JSON.parse(await new File(localUri).text()) as Licenses);
}

/** The work of others Misty is made with, and the terms it comes under. */
export function LicensesScreen({ route, navigation }: NativeStackScreenProps<Pages, "Licenses">) {
  const at = route.params?.at;
  const [licenses, setLicenses] = useState(read);
  const { problem, retry } = useLoad(
    useCallback(async () => setLicenses(await readLicenses()), []),
  );
  const one = at === undefined ? undefined : licenses?.entries[at];
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={one?.name ?? "Third-party notices"}
        line={one ? [one.version, one.license].filter(Boolean).join(" · ") : undefined}
        onBack={navigation.goBack}
      />
      {!licenses ? (
        <PaneLoading label="Loading the notices" problem={problem} onRetry={retry} />
      ) : one ? (
        <Words of={one} text={licenses.texts[one.text] ?? ""} />
      ) : (
        <List
          entries={licenses.entries}
          onOpen={(index) => navigation.push("Licenses", { at: index })}
        />
      )}
    </View>
  );
}

function List({ entries, onOpen }: { entries: License[]; onOpen: (index: number) => void }) {
  const { bottom } = useSafeAreaInsets();
  const [query, setQuery] = useState("");
  const shown = useMemo(() => {
    const wanted = query.trim().toLowerCase();
    return entries
      .map((entry, index) => ({ ...entry, index }))
      .filter(({ name, license }) => `${name} ${license}`.toLowerCase().includes(wanted));
  }, [entries, query]);
  return (
    <>
      <SearchField
        label="Search the notices"
        placeholder="Search"
        value={query}
        onChangeText={setQuery}
        className="mx-3 my-2"
      />
      <FlatList
        data={shown}
        keyExtractor={({ index }) => String(index)}
        keyboardShouldPersistTaps="handled"
        keyboardDismissMode={keyboardDismissMode}
        contentContainerStyle={{ paddingBottom: bottom + 18, flexGrow: 1 }}
        ListEmptyComponent={<EmptyState title="Nothing matches" />}
        renderItem={({ item }) => (
          <GroupRow
            label={item.name}
            line={[item.version, item.license].filter(Boolean).join(" · ")}
            onPress={() => onOpen(item.index)}
          />
        )}
      />
    </>
  );
}

function Words({ of: { sourceUrl }, text }: { of: License; text: string }) {
  const { bottom } = useSafeAreaInsets();
  return (
    <ScrollView
      contentContainerClassName="gap-4 px-4 pt-3"
      contentContainerStyle={{ paddingBottom: bottom + 18 }}
    >
      {sourceUrl ? (
        <Button
          size="sm"
          label="View source"
          icon={ExternalLink}
          className="self-start"
          onPress={() => void Linking.openURL(sourceUrl)}
        />
      ) : null}
      {/* One long text is more than Android draws at once. */}
      {text.split(/\n{2,}/).map((part, index) => (
        <Text key={index} selectable size="meta">
          {part}
        </Text>
      ))}
    </ScrollView>
  );
}
