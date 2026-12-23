import { memoryDeleteLine, memoryScopeLine } from "@misty/work/memory/memory_api";
import { ActionSheet, Button, ButtonPair, ConfirmSheet, Field, FormBody, GroupRow, IconButton, Notice, PageHeader, RowGroup } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Globe, Lock, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useChats } from "@/model/chat_store";
import { useMemory } from "@/model/memory_store";
import type { Pages } from "@/shell/pages";

/** Writes something down for the agents, or changes it. Who can read it is settled when it is new. */
export function MemoryEditorScreen({ route, navigation }: NativeStackScreenProps<Pages, "MemoryEditor">) {
  const [before] = useState(() => useMemory.getState().entries?.find(({ item }) => item.id === route.params?.id));
  const spaces = useChats((state) => state.spaces);
  const [title, setTitle] = useState(before?.item.title ?? "");
  const [body, setBody] = useState(before?.item.body ?? "");
  const [spaceId, setSpaceId] = useState(before?.scope === "space" ? before.spaceId : undefined);
  const [sheet, setSheet] = useState<"readers" | "delete">();
  const { doing, problem, run } = useDoing();
  const scope = spaceId ? "space" : "private";
  const same = title.trim() === before?.item.title && body.trim() === before?.item.body;
  const save = async () => {
    if (await run("save", () => useMemory.getState().save({ title, body, spaceId }, before))) navigation.goBack();
  };
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={before ? "Memory" : "New memory"}
        onBack={navigation.goBack}
        actions={before ? <IconButton label="Delete memory" icon={Trash2} disabled={Boolean(doing)} onPress={() => setSheet("delete")} /> : undefined}
      />
      <FormBody
        contentStyle={{ paddingTop: 14, paddingBottom: 18, gap: 18 }}
        footClassName="px-3"
        foot={
          <>
            {problem ? <Notice tone="error" message={problem} /> : null}
            <ButtonPair>
              <Button size="lg" variant="quiet" label="Cancel" disabled={Boolean(doing)} onPress={navigation.goBack} />
              <Button size="lg" variant="primary" label="Save" busy={doing === "save"} disabled={!title.trim() || !body.trim() || same} onPress={() => void save()} />
            </ButtonPair>
          </>
        }
      >
        <RowGroup note={memoryScopeLine[scope]}>
          <GroupRow
            icon={spaceId ? Globe : Lock}
            label="Who can read it"
            value={spaces.find((space) => space.id === spaceId)?.name ?? "Private"}
            onPress={before ? undefined : () => setSheet("readers")}
          />
        </RowGroup>
        <View className="gap-4 px-3">
          <Field label="Title" value={title} onChangeText={setTitle} maxLength={200} returnKeyType="next" />
          <Field label="What to remember" value={body} onChangeText={setBody} multiline className="min-h-40" />
        </View>
      </FormBody>
      <ActionSheet
        open={sheet === "readers"}
        onClose={() => setSheet(undefined)}
        label="Who can read it"
        rows={[
          { label: "Private", detail: "You and your Bots", icon: Lock, selected: !spaceId, onPress: () => setSpaceId(undefined) },
          ...spaces.map((space) => ({ label: space.name, detail: "Everyone in it and its Bots", icon: Globe, selected: space.id === spaceId, onPress: () => setSpaceId(space.id) })),
        ]}
      />
      <ConfirmSheet
        open={sheet === "delete"}
        onClose={() => setSheet(undefined)}
        title={`Delete “${before?.item.title ?? ""}”?`}
        body={memoryDeleteLine[scope]}
        confirm="Delete"
        danger
        onConfirm={async () => {
          if (before) await useMemory.getState().remove(before);
          navigation.goBack();
        }}
      />
    </View>
  );
}
