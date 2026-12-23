import { Folder, ScrollText, Server } from "lucide-react";
import { Button, ListRow, Mark, Text, hasMark } from "@misty/ui";
import { extensionFacts, type UnifiedExtensionItem } from "./extension_items";

const kindIcon = { builtin: Folder, skill: ScrollText, mcp: Server };

export function ExtensionRow({
  item,
  busy,
  onOpen,
}: {
  item: UnifiedExtensionItem;
  busy: boolean;
  onOpen: () => void;
}) {
  return (
    <ListRow
      label={item.name}
      leading={item.mark && hasMark(item.mark) ? <Mark of={item.mark} /> : kindIcon[item.kind]}
      description={extensionFacts(item)}
      trailing={<ExtensionRowEnd item={item} busy={busy} />}
      onOpen={onOpen}
    />
  );
}

function ExtensionRowEnd({ item, busy }: { item: UnifiedExtensionItem; busy: boolean }) {
  if (item.hasUpdate && item.onUpdate) {
    return (
      <Button size="sm" variant="secondary" disabled={busy} onClick={() => void item.onUpdate?.()}>
        Update
      </Button>
    );
  }
  if (item.installed) {
    return (
      <Text size="caption" tone="muted">
        {item.builtin ? "Built-in" : "Installed"}
      </Text>
    );
  }
  const blocked = item.securityVerdict === "blocked";
  return (
    <Button
      size="sm"
      variant={blocked ? "quiet" : "secondary"}
      disabled={busy || blocked}
      onClick={() => void item.onPrimaryAction?.()}
    >
      {blocked ? "Blocked" : item.url ? "Connect" : "Install"}
    </Button>
  );
}
