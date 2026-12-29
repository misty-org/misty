import { CircleArrowUp, Download, Folder, Plug, ScrollText, Server } from "lucide-react";
import { Button, ListRow, Mark, StateMark, Text, hasMark } from "@misty/ui";
import { extensionFacts, type UnifiedExtensionItem } from "./extension_items";

const kindIcon = { builtin: Folder, skill: ScrollText, mcp: Server };

export function ExtensionRow({
  item,
  busy,
  readOnly,
  onOpen,
}: {
  item: UnifiedExtensionItem;
  busy: boolean;
  /** The computer it is on can't be asked now. */
  readOnly?: boolean;
  onOpen: () => void;
}) {
  return (
    <ListRow
      label={item.name}
      leading={item.mark && hasMark(item.mark) ? <Mark of={item.mark} /> : kindIcon[item.kind]}
      description={extensionFacts(item)}
      trailing={<ExtensionRowEnd item={item} busy={busy} readOnly={readOnly} />}
      onOpen={onOpen}
    />
  );
}

function ExtensionRowEnd({
  item,
  busy,
  readOnly,
}: {
  item: UnifiedExtensionItem;
  busy: boolean;
  readOnly?: boolean;
}) {
  if (item.signIn?.waiting) {
    return <StateMark kind="waiting" label="Finish signing in on that computer" />;
  }
  if (item.hasUpdate && item.onUpdate && !readOnly) {
    return (
      <Button
        size="sm"
        variant="secondary"
        icon={CircleArrowUp}
        disabled={busy}
        onClick={() => void item.onUpdate?.()}
      >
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
  if (readOnly) return null;
  const blocked = item.securityVerdict === "blocked";
  return (
    <Button
      size="sm"
      variant={blocked ? "quiet" : "secondary"}
      icon={blocked ? undefined : item.url ? Plug : Download}
      disabled={busy || blocked}
      onClick={() => void item.onPrimaryAction?.()}
    >
      {blocked ? "Blocked" : item.url ? "Connect" : "Install"}
    </Button>
  );
}
