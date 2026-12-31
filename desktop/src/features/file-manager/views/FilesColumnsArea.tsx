// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { memo, useMemo } from "react";
import { PropertyList, Text } from "@misty-ui/desktop";
import { ColumnsView } from "./ColumnsView";
import { dragAcross } from "@/features/file-manager/transfers/fileDrag";
import { FilePreview } from "@/features/file-manager/inspector/FilePreview";
import type { FilesSort } from "@/features/file-manager/settings/filesChoices";
import { formatBytes, formatDate, kindOf } from "@/features/file-manager/format";
import { ItemMenuFor } from "@/features/file-manager/ItemMenu";
import { samePlace, type FileItem } from "@/features/file-manager/model";
import { usePane } from "@/features/file-manager/paneContext";
import { filtering, passes } from "@/features/file-manager/search/searchFilters";
import { useBrowser } from "@/features/file-manager/store/browserStore";
import { useCut } from "@/features/file-manager/store/cutStore";
import { useTabsStore } from "@/features/file-manager/store/tabsStore";

function ColumnPreview({ item }: { item: FileItem }) {
  return (
    <div className="flex flex-col gap-3">
      <div className="relative h-48 min-h-0 overflow-hidden">
        <FilePreview key={item.id} item={item} compact />
      </div>
      <Text weight="semibold" tone="bright" full>
        {item.name}
      </Text>
      <PropertyList
        label="Info"
        layout="stacked"
        items={[
          { label: "Kind", value: kindOf(item) },
          { label: "Size", value: formatBytes(item.size) },
          { label: "Modified", value: formatDate(item.modifiedMs) },
        ]}
      />
    </div>
  );
}

export const ColumnsArea = memo(function ColumnsArea({
  shown,
  hidden,
  sort,
}: {
  shown: Map<string, FileItem>;
  hidden: boolean;
  sort: FilesSort | undefined;
}) {
  const { store, actions } = usePane();
  const tabs = useTabsStore();
  const place = useBrowser((state) => state.place);
  const root = useBrowser((state) => state.columnRoot);
  const selected = useBrowser((state) => state.selected);
  const cut = useCut((state) => state.ids);
  const filters = useBrowser((state) => state.filters);
  const keep = useMemo(() => {
    if (!filtering(filters)) return undefined;
    const now = Date.now();
    return (item: FileItem) => passes(item, filters, now);
  }, [filters]);
  const ids = useMemo(() => [...selected], [selected]);
  const one = ids.length === 1 ? shown.get(ids[0]) : undefined;
  return (
    <ColumnsView
      root={root}
      place={place}
      hidden={hidden}
      sort={sort}
      keep={keep}
      selected={ids}
      cut={cut}
      preview={one && !one.folder ? <ColumnPreview item={one} /> : undefined}
      onPick={(at, id, event, columnOrder) => {
        const state = store.getState();
        if (samePlace(at, state.place)) state.pick(id, columnOrder, event);
        else state.go(at, { replace: true, select: [id] });
      }}
      onFolder={(at) => {
        const state = store.getState();
        if (samePlace(at, state.place)) state.select([]);
        else state.go(at, { replace: true });
      }}
      onOpen={actions.open}
      onOpenTab={tabs.getState().openTab}
      menu={(item) => <ItemMenuFor item={item} />}
      onDrop={(folder, items, copy) => actions.dropInto(folder, items, copy, dragAcross())}
      onDwell={(at, item) => store.getState().go(at, { replace: true, select: [item.id] })}
    />
  );
});
