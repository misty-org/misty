import type { ComponentProps, ReactNode } from "react";
import { Globe } from "lucide-react";
import { AgentPulse, Badge, cn, Text } from "@misty-ui/desktop";
import { personTone } from "@shared/lib/personTone";
import { LivePage } from "./LivePage";

/**
 * The small live view of an agent's page, with its name and buttons on top. While the agent works on it, the frame
 * glows in the agent's color. The agent's cursor is part of the page's picture.
 */
export function PagePicture({
  page,
  title,
  agentId,
  paused = false,
  actions,
  fills = false,
  onGrab,
  className,
  ...box
}: {
  page: { viewId: string; runId?: string; working: boolean };
  title: string;
  agentId?: string;
  paused?: boolean;
  actions: ReactNode;
  /** It fills its box instead of keeping a screen's shape. */
  fills?: boolean;
  /** What dragging its bar does. */
  onGrab: Pick<ComponentProps<"div">, "onPointerDown" | "onPointerMove" | "onPointerUp">;
} & Pick<ComponentProps<"div">, "className" | "style">) {
  return (
    <div
      role="region"
      aria-label="Live view of the agent's page"
      className={cn(
        "flex flex-col overflow-hidden rounded-[var(--radius-lg)] border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-pane p-1 shadow-xl",
        className,
      )}
      {...box}
    >
      {page.working ? (
        <AgentPulse kind="glow" tones={[personTone(agentId ?? "")]} paused={paused} />
      ) : null}
      <div className="relative flex min-h-0 flex-1 flex-col overflow-hidden rounded-[inherit] bg-pane">
        <div
          {...onGrab}
          className="flex cursor-grab items-center justify-between gap-1.5 border-b border-[var(--workbench-divider)] bg-row-hover px-2.5 py-1.5 select-none active:cursor-grabbing"
        >
          <div className="flex min-w-0 items-center gap-1.5">
            <Globe className="shrink-0 text-tone-blue" aria-hidden="true" />
            <Text size="caption" weight="medium">
              {title}
            </Text>
            {paused ? <Badge tone="amber">Paused</Badge> : null}
          </div>
          <div className="flex shrink-0 items-center gap-0.5">{actions}</div>
        </div>
        <div
          className={cn(
            "w-full bg-surface-subtle",
            fills ? "min-h-0 flex-1" : "aspect-video flex-none",
          )}
        >
          <LivePage key={page.viewId} viewId={page.viewId} runId={page.runId} label={title} />
        </div>
      </div>
    </div>
  );
}
