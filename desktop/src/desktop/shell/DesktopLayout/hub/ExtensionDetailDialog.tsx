import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Mark,
  PropertyList,
  SettingsRow,
  SettingsSection,
  Switch,
  Text,
  hasMark,
  type PropertyListItem,
} from "@misty/ui";
import { extensionPlace, verdictBadges } from "@misty/work/extensions/extension_items";
import { ENGINE_NAMES, OFFERED_ENGINES } from "@/features/engine-config/channels";
import { kindLabel, type BotOption, type UnifiedExtensionItem } from "./extension_items";

function details(item: UnifiedExtensionItem): PropertyListItem[] {
  const facts: PropertyListItem[] = [{ label: "Type", value: kindLabel(item.kind) }];
  if (item.version) facts.push({ label: "Version", value: item.version });
  facts.push({ label: "Source", value: item.source });
  if (item.securityVerdict) {
    const { label, tone } = verdictBadges[item.securityVerdict];
    facts.push({ label: "Scan", value: <Badge tone={tone}>{label}</Badge> });
  }
  const place = extensionPlace(item);
  if (place) facts.push(place);
  return facts;
}

export function ExtensionDetailDialog({
  item,
  bots,
  busy,
  onClose,
  onToggleEngine,
  onToggleBot,
}: {
  item: UnifiedExtensionItem;
  bots: readonly BotOption[];
  busy?: boolean;
  onClose: () => void;
  onToggleEngine?: (engineId: string, enabled: boolean) => void;
  onToggleBot?: (botId: string, enabled: boolean) => void;
}) {
  const showMark = Boolean(item.mark && hasMark(item.mark));

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="max-w-md">
        <DialogHeader>
          <div className="flex items-center gap-2.5">
            {showMark ? <Mark of={item.mark!} /> : null}
            <DialogTitle>{item.name}</DialogTitle>
          </div>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          {item.description ? (
            <Text size="meta" tone="muted" wrap>
              {item.description}
            </Text>
          ) : null}

          <PropertyList layout="info" label={`About ${item.name}`} items={details(item)} />

          {item.installed && onToggleEngine ? (
            <SettingsSection title="Enabled for engines">
              {OFFERED_ENGINES.map((engine) => (
                <SettingsRow key={engine} label={ENGINE_NAMES[engine]} compact>
                  <Switch
                    aria-label={`Enable ${item.name} for ${ENGINE_NAMES[engine]}`}
                    checked={item.enabledEngines.includes(engine)}
                    onCheckedChange={(next) => onToggleEngine(engine, next)}
                  />
                </SettingsRow>
              ))}
            </SettingsSection>
          ) : null}

          {item.installed && onToggleBot && bots.length > 0 ? (
            <SettingsSection title="Enabled for bots">
              {bots.map((bot) => (
                <SettingsRow key={bot.id} label={bot.name} compact>
                  <Switch
                    aria-label={`Enable ${item.name} for ${bot.name}`}
                    checked={item.enabledBots.includes(bot.id)}
                    onCheckedChange={(next) => onToggleBot(bot.id, next)}
                  />
                </SettingsRow>
              ))}
            </SettingsSection>
          ) : null}
        </DialogBody>
        <DialogFooter
          start={
            item.installed && item.onUninstall && !item.builtin ? (
              <Button
                variant="danger"
                disabled={busy}
                onClick={() => {
                  void item.onUninstall?.();
                  onClose();
                }}
              >
                {item.connected ? "Disconnect" : "Uninstall"}
              </Button>
            ) : null
          }
        >
          {(!item.installed && item.onPrimaryAction) || (item.hasUpdate && item.onUpdate) ? (
            <Button variant="quiet" onClick={onClose}>
              Close
            </Button>
          ) : null}
          {!item.installed && item.onPrimaryAction ? (
            <Button
              variant="primary"
              disabled={busy || item.securityVerdict === "blocked"}
              onClick={() => {
                void item.onPrimaryAction?.();
                onClose();
              }}
            >
              {item.url ? "Connect" : "Install"}
            </Button>
          ) : item.hasUpdate && item.onUpdate ? (
            <Button
              variant="primary"
              disabled={busy}
              onClick={() => {
                void item.onUpdate?.();
                onClose();
              }}
            >
              Update
            </Button>
          ) : (
            <Button variant="primary" onClick={onClose}>
              Done
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
