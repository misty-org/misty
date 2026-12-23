import { Monitor, RefreshCw, ShieldAlert } from "lucide-react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  MenuItem,
  Separator,
  Text,
  notify,
} from "@misty/ui";
import { movedBot } from "@misty/work/bots/bot_identity";
import { useBotsStore, type BotRecord } from "@/features/sessions";
import { errorText } from "@/shared/lib/format";
import type { useBotHost } from "./use_bot_host";

type BotHost = ReturnType<typeof useBotHost>;

/** Why the Bot can't work right now, with another computer to move it to. */
export function BotBlockedBanner({
  bot,
  host,
  message,
}: {
  bot: BotRecord;
  host: BotHost;
  message: string;
}) {
  const upsertBot = useBotsStore((state) => state.upsertBot);

  function moveTo(candidate: BotHost["swapCandidates"][number]) {
    void upsertBot(movedBot(bot, candidate))
      .then(() => notify({ message: `Moved ${bot.name} to ${candidate.name}. Context preserved.` }))
      .catch((err: unknown) => notify({ tone: "error", message: errorText(err) }));
  }

  return (
    <>
      <div
        role="status"
        data-testid="bot-blocked-banner"
        className="flex shrink-0 items-center justify-between gap-2 px-4 py-1.5"
      >
        <div className="flex min-w-0 items-center gap-2">
          <Text bare tone="waiting" className="flex flex-none">
            <ShieldAlert aria-hidden="true" />
          </Text>
          <Text size="caption" tone="muted" wrap>
            {message}
          </Text>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          {host.swapCandidates.length > 0 ? (
            <DropdownMenu modal={false}>
              <DropdownMenuTrigger asChild>
                <Button size="sm" variant="secondary" icon={Monitor}>
                  Swap device
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end" width="sm" data-misty-layer-portal>
                {host.swapCandidates.map((candidate) => (
                  <MenuItem
                    key={candidate.id}
                    label={candidate.isCurrent ? `${candidate.name} (This device)` : candidate.name}
                    onSelect={() => moveTo(candidate)}
                  />
                ))}
              </DropdownMenuContent>
            </DropdownMenu>
          ) : null}
          <Button
            size="sm"
            variant="quiet"
            icon={RefreshCw}
            disabled={host.probing}
            onClick={() => void host.refreshHostState(true)}
          >
            Re-check
          </Button>
        </div>
      </div>
      <Separator />
    </>
  );
}
