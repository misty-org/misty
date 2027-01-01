import {
  ActionSheet,
  ConfirmSheet,
  EmptyState,
  Notice,
  PageHeader,
  PaneLoading,
  SearchField,
  afterSheet,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { ArchiveRestore, Trash2 } from "lucide-react-native";
import { useEffect, useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useDoing } from "@/state/asked";
import { useStore } from "@/state/store";
import type { Conversation } from "@/state/types";
import type { Pages } from "@/app/shell/pages";
import { ConversationRow } from "./ConversationRow";

/** The conversations that left the list, on any of the owner's devices and from every Space. */
export function ArchivedScreen({ navigation }: NativeStackScreenProps<Pages, "Archived">) {
  const { bottom } = useSafeAreaInsets();
  const { archived, loaded, problem: unread, loadList, restore, remove } = useStore();
  const [picked, setPicked] = useState<Conversation>();
  const [step, setStep] = useState<"menu" | "delete">();
  const [query, setQuery] = useState("");
  const { problem, run } = useDoing();
  useEffect(() => void loadList(), [loadList]);
  const asked = query.trim().toLowerCase();
  const shown = archived
    .filter((item) => item.title.toLowerCase().includes(asked))
    .sort((a, b) => b.updated_at.localeCompare(a.updated_at));
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Archived conversations" onBack={navigation.goBack} />
      {problem ? <Notice tone="error" message={problem} className="mx-3 mb-2" /> : null}
      {!loaded ? (
        <PaneLoading
          label="Loading archived conversations"
          problem={unread}
          onRetry={() => void loadList()}
        />
      ) : archived.length ? (
        <ScrollView
          className="flex-1"
          keyboardShouldPersistTaps="handled"
          contentContainerStyle={{ paddingBottom: bottom + 18 }}
        >
          <SearchField
            label="Search archived conversations"
            value={query}
            onChangeText={setQuery}
            className="mx-3 mb-2"
          />
          {shown.map((item) => (
            <ConversationRow
              key={item.id}
              conversation={item}
              onPress={() => {
                setPicked(item);
                setStep("menu");
              }}
            />
          ))}
          {shown.length ? null : <EmptyState title={`Nothing matches “${query.trim()}”`} />}
        </ScrollView>
      ) : (
        <EmptyState title="Nothing is archived" />
      )}
      <ActionSheet
        open={step === "menu"}
        onClose={() => setStep(undefined)}
        label={picked?.title || "Conversation"}
        rows={[
          {
            label: "Bring back",
            icon: ArchiveRestore,
            onPress: () => picked && void run("restore", () => restore(picked.id)),
          },
          {
            label: "Delete",
            icon: Trash2,
            danger: true,
            onPress: () => afterSheet(() => setStep("delete")),
          },
        ]}
      />
      <ConfirmSheet
        danger
        open={step === "delete"}
        onClose={() => setStep(undefined)}
        title={`Delete “${picked?.title || "this conversation"}”?`}
        body="It is deleted on all of your devices, with everything said in it. The files it changed stay as they are."
        confirm="Delete"
        onConfirm={async () => picked && (await remove(picked.id))}
      />
    </View>
  );
}
