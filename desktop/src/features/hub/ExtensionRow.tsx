import { CircleArrowUp, Download, Folder, Plug, ScrollText, Server } from "lucide-react";
import { AgentLogo, Badge, Button, ListRow, Mark, StateMark, hasMark } from "@misty-ui/desktop";
import { ENGINE_NAMES, OFFERED_ENGINES } from "@features/agents/engine-config/channels";
import { extensionFacts, type UnifiedExtensionItem } from "./extensionItems";

const kindIcon = { builtin: Folder, skill: ScrollText, mcp: Server };

export function ExtensionRow({
  item,
  busy,
  readOnly,
  selected,
  onOpen,
}: {
  item: UnifiedExtensionItem;
  busy: boolean;
  /** The computer it is on can't be asked now. */
  readOnly?: boolean;
  selected?: boolean;
  onOpen: () => void;
}) {
  const description = item.description?.trim() || extensionFacts(item);
  const badge =
    item.sourceKind === "project" ? (
      <Badge>Project</Badge>
    ) : item.hasUpdate && !item.onUpdate ? (
      <Badge tone="blue">Update</Badge>
    ) : undefined;

  return (
    <ListRow
      label={item.name}
      leading={item.mark && hasMark(item.mark) ? <Mark of={item.mark} /> : kindIcon[item.kind]}
      description={description}
      badge={badge}
      selected={selected}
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
    const activeEngines = OFFERED_ENGINES.filter((engine) => item.enabledEngines.includes(engine));
    if (!activeEngines.length) return null;
    return (
      <span
        className="flex items-center gap-1"
        aria-label={`Enabled on ${activeEngines.length} engines`}
      >
        {activeEngines.map((engine) => (
          <AgentLogo key={engine} agent={engine} name={ENGINE_NAMES[engine]} />
        ))}
      </span>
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
