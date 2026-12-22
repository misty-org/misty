import { ShieldAlert, ShieldCheck, ShieldX } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Mark,
  Switch,
  Text,
  hasMark,
} from "@misty/ui";
import { ENGINE_NAMES, OFFERED_ENGINES } from "@/features/engine-config/channels";
import type { SecurityVerdict } from "@/features/extensions/security";

export interface BotOption {
  id: string;
  name: string;
}

export interface UnifiedExtensionItem {
  id: string;
  name: string;
  kind: "mcp" | "skill" | "builtin";
  source: string;
  description: string;
  version?: string;
  mark?: string;
  installed: boolean;
  builtin?: boolean;
  connected?: boolean;
  securityVerdict?: SecurityVerdict;
  hasUpdate?: boolean;
  updateCommitSha?: string;
  path?: string;
  url?: string;
  commandSummary?: string;
  writable?: boolean;
  enabledEngines: string[];
  enabledBots: string[];
  onPrimaryAction?: () => void | Promise<void>;
  onUpdate?: () => void | Promise<void>;
  onUninstall?: () => void | Promise<void>;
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
            {showMark ? <Mark of={item.mark!} size={20} /> : null}
            <DialogTitle>{item.name}</DialogTitle>
          </div>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <div className="flex flex-wrap items-center gap-2 text-caption text-muted">
            <span>{item.kind === "mcp" ? "MCP" : item.kind === "skill" ? "Skill" : "Built-in"}</span>
            {item.version ? <span>· v{item.version}</span> : null}
            <span>· {item.source}</span>
            {item.securityVerdict ? (
              <span className="inline-flex items-center gap-1">
                ·{" "}
                {item.securityVerdict === "safe" ? (
                  <>
                    <ShieldCheck className="size-3.5 text-tone-green" /> Safe
                  </>
                ) : item.securityVerdict === "warning" ? (
                  <>
                    <ShieldAlert className="size-3.5 text-tone-amber" /> Warning
                  </>
                ) : (
                  <>
                    <ShieldX className="size-3.5 text-tone-red" /> Blocked
                  </>
                )}
              </span>
            ) : null}
          </div>

          {item.description ? (
            <Text size="meta" tone="muted" wrap>
              {item.description}
            </Text>
          ) : null}

          {item.url || item.path || item.commandSummary ? (
            <Text size="caption" tone="muted" className="break-all font-mono">
              {item.url ?? item.commandSummary ?? item.path}
            </Text>
          ) : null}

          {item.installed && onToggleEngine ? (
            <div className="flex flex-col gap-1 pt-2">
              <Text size="caption" tone="muted">
                Enabled for engines
              </Text>
              {OFFERED_ENGINES.map((engine) => {
                const checked = item.enabledEngines.includes(engine);
                return (
                  <div
                    key={engine}
                    className="flex items-center justify-between rounded-md px-1 py-1.5"
                  >
                    <Text size="meta">{ENGINE_NAMES[engine]}</Text>
                    <Switch
                      aria-label={`Enable ${item.name} for ${ENGINE_NAMES[engine]}`}
                      checked={checked}
                      onCheckedChange={(next) => onToggleEngine(engine, next)}
                    />
                  </div>
                );
              })}
            </div>
          ) : null}

          {item.installed && onToggleBot && bots.length > 0 ? (
            <div className="flex flex-col gap-1 pt-2">
              <Text size="caption" tone="muted">
                Enabled for bots
              </Text>
              {bots.map((bot) => {
                const checked = item.enabledBots.includes(bot.id);
                return (
                  <div
                    key={bot.id}
                    className="flex items-center justify-between rounded-md px-1 py-1.5"
                  >
                    <Text size="meta">{bot.name}</Text>
                    <Switch
                      aria-label={`Enable ${item.name} for ${bot.name}`}
                      checked={checked}
                      onCheckedChange={(next) => onToggleBot(bot.id, next)}
                    />
                  </div>
                );
              })}
            </div>
          ) : null}
        </DialogBody>
        <DialogFooter>
          {item.installed && item.onUninstall && !item.builtin ? (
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
          ) : (
            <Button variant="quiet" onClick={onClose}>
              Close
            </Button>
          )}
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
              Update{item.updateCommitSha ? ` (${item.updateCommitSha.slice(0, 7)})` : ""}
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
