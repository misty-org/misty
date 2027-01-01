import {
  extendItemFields,
  type FieldEntry,
  type ItemField,
  type ItemFieldCatalog,
} from "@misty-ui/shared/review";
import { askApp } from "@misty/agent-kit/host/appRequests";
import {
  BottomSheet,
  Button,
  ButtonPair,
  Notice,
  OptionRow,
  SearchField,
  SectionHeading,
  Spinner,
  Text,
} from "@misty-ui/mobile";
import { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { askWorkspace, useDoing } from "@/state/asked";
import { reasonOf } from "@/state/reason";
import { useWorkspace } from "./AskedPage";
import { targetOf, type ForgeItem } from "./forgeItem";

const words: Record<ItemField, { title: string; find: string; rest: string; none: string }> = {
  labels: {
    title: "Labels",
    find: "Find a label",
    rest: "Repository labels",
    none: "No labels match.",
  },
  assignees: {
    title: "Assignees",
    find: "Find a person",
    rest: "People who can be assigned",
    none: "Nobody matches.",
  },
};

/** Sets an item's labels or who it is assigned to, one at a time, as the provider takes them. */
export function ItemFieldSheet({
  field,
  item,
  workspaceId,
  onClose,
}: {
  field?: ItemField;
  item: ForgeItem;
  workspaceId: string;
  onClose: () => void;
}) {
  const { computer } = useWorkspace(workspaceId);
  const [kept, setKept] = useState<ItemField>("labels");
  if (field && field !== kept) setKept(field);
  const [catalog, setCatalog] = useState<ItemFieldCatalog>();
  const [unread, setUnread] = useState<string>();
  const [query, setQuery] = useState("");
  const { doing, problem, setProblem, run } = useDoing();
  const { number, url, headSha } = targetOf(item);
  const computerId = computer?.id;
  const read = useCallback(
    async (of: ItemField, before?: ItemFieldCatalog) => {
      if (!computerId) return;
      setUnread(undefined);
      try {
        const page = (before?.page ?? 0) + 1;
        const found = await askApp(computerId, "items.fields", {
          workspace: workspaceId,
          number,
          url,
          headSha,
          field: of,
          page,
        });
        setCatalog(extendItemFields(page, found, before));
      } catch (reason) {
        setCatalog(undefined);
        setUnread(reasonOf(reason));
      }
    },
    [computerId, headSha, number, url, workspaceId],
  );
  useEffect(() => {
    if (!field) return;
    setCatalog(undefined);
    setQuery("");
    setProblem(undefined);
    void read(field);
  }, [field, read, setProblem]);
  const { title, find, rest, none } = words[kept];
  const wanted = query.trim().toLowerCase();
  const matches = (entry: FieldEntry) => entry.name.toLowerCase().includes(wanted);
  const set = catalog?.selected.filter(matches) ?? [];
  const more = catalog?.candidates.filter(({ value }) => matches(value)) ?? [];
  const pick = (value: FieldEntry, page: number, action: "add" | "remove") => {
    if (!catalog || doing) return;
    void run(String(value.id), async () => {
      try {
        await askWorkspace(workspaceId, "items.field", {
          number,
          url,
          headSha,
          change: {
            viewer: catalog.viewer,
            revision: catalog.revision,
            expected: catalog.selected,
            field: kept,
            value,
            page,
            action,
          },
        });
      } finally {
        // It can have been changed even when the answer got lost, so this shows what is there now.
        await read(kept);
      }
    });
  };
  const row = (value: FieldEntry, page: number, selected: boolean) => (
    <OptionRow
      key={value.id}
      many
      label={value.name}
      selected={selected}
      disabled={Boolean(doing)}
      detail={doing === String(value.id) ? "Saving" : undefined}
      onPress={() => pick(value, page, selected ? "remove" : "add")}
    />
  );
  return (
    <BottomSheet
      full
      open={Boolean(field)}
      onClose={onClose}
      title={title}
      footer={
        <ButtonPair className="px-3 pt-2">
          {[
            ...(catalog?.hasMore && catalog.page < 100
              ? [
                  <Button
                    key="more"
                    size="lg"
                    variant="quiet"
                    label="Load more"
                    disabled={Boolean(doing)}
                    onPress={() => void read(kept, catalog)}
                  />,
                ]
              : []),
            <Button key="done" size="lg" variant="secondary" label="Done" onPress={onClose} />,
          ]}
        </ButtonPair>
      }
    >
      <SearchField label={find} value={query} onChangeText={setQuery} className="mx-3 mb-2" />
      {problem ? <Notice tone="error" message={problem} className="mx-3 mb-2" /> : null}
      {unread ? (
        <Notice
          tone="error"
          message={unread}
          action={{ label: "Try again", onPress: () => void read(kept) }}
          className="mx-3"
        />
      ) : !catalog ? (
        <View className="items-center py-6">
          <Spinner label={`Reading the ${kept}`} />
        </View>
      ) : (
        <>
          {set.length ? <SectionHeading title="Set now" /> : null}
          {set.map((value) => row(value, 1, true))}
          {more.length ? <SectionHeading title={rest} /> : null}
          {more.map(({ value, page }) => row(value, page, false))}
          {set.length || more.length ? null : (
            <Text tone="muted" className="p-6 text-center">
              {none}
            </Text>
          )}
          <Text size="meta" tone="muted" className="px-4 pt-3">
            Changes are made as @{catalog.viewer.name}.
          </Text>
        </>
      )}
    </BottomSheet>
  );
}
