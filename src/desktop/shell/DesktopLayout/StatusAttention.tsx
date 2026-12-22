// Orca's status-bar/attention/StatusBarAttentionPill, adapted to Misty's
// explicit update flow and human-reviewed agent threads. See NOTICE.
import { AlertCircle, Download, MessageSquareDot, RotateCw } from "lucide-react";
import { useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import {
  Button,
  NavRow,
  NavRowLabel,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Text,
} from "@misty/ui";
import { agentThreadPath, useThreadStore } from "@/features/agents";
import { useSpaceWindowStore, type WorkspaceView } from "@/features/app-windows";
import { useSpaceConversationList, useWindowSpace } from "@/features/spaces";
import {
  useSelfUpdate,
  selfUpdatePercent,
  checkSelfUpdate,
  isNoReleaseError,
} from "@/features/updater";
import { routes } from "@/shell/routes";
import { useBottomBarOpen } from "./bottom_bar_open_context";
import { revealDestination } from "./use_shell_navigation";

interface ThreadAlert {
  route: string;
  title: string;
  failed: boolean;
}

function useThreadAlerts() {
  const space = useWindowSpace();
  const current = useSpaceWindowStore((s) => s.identity.spaceId);
  const id = space?.id === current ? current : null;
  const conversations = useSpaceConversationList(id ?? "").data;
  const channels = useThreadStore((s) => s.channels);
  const threads = useThreadStore((s) => s.threads);
  const alerts: ThreadAlert[] = [];
  if (!id || !conversations) return alerts;
  const available = new Set(
    conversations
      .filter((c) => c.kind === "agent" && !c.archived_at && c.readable !== false)
      .map((c) => c.id),
  );
  for (const channel of Object.values(channels)) {
    const { spaceId, channelId } = channel.place;
    if (spaceId !== id || !available.has(channelId)) continue;
    for (const thread of channel.threads) {
      const entry = threads[thread.id];
      const failed = Boolean(entry?.pending.some((p) => p.failed));
      if (
        thread.space_id !== id ||
        thread.conversation_id !== channelId ||
        (!failed && thread.last_seq <= thread.read_seq)
      )
        continue;
      alerts.push({
        route: agentThreadPath(id, channelId, thread.id),
        title: channel.titles[thread.id] || thread.title || "Agent session",
        failed,
      });
    }
  }
  return alerts.sort((a, b) => Number(b.failed) - Number(a.failed));
}

export function StatusAttention(props?: {
  popoverSide?: "top" | "bottom";
  onOpen?(view: WorkspaceView): void;
}) {
  const alerts = useThreadAlerts();
  const [open, setOpen] = useState(false);
  const update = useSelfUpdate();
  const navigate = useNavigate();
  const here = useLocation();
  const contextOpen = useBottomBarOpen();
  const openView = props?.onOpen ?? contextOpen;
  const popoverSide = props?.popoverSide ?? "top";
  const failure = update.phase === "failed" && !isNoReleaseError(update.error);
  const available = ["available", "downloading", "ready"].includes(update.phase);
  const total = alerts.length + Number(available || failure);
  if (!total) return null;
  const problem = failure || alerts.some((a) => a.failed);
  const progress = update.phase === "downloading" ? selfUpdatePercent(update) : null;
  const label = failure
    ? "Update check failed"
    : update.phase === "ready"
      ? "Update ready"
      : update.phase === "downloading"
        ? "Downloading update"
        : "Update available";
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button
          variant="secondary"
          className="tabular-nums"
          icon={problem ? AlertCircle : alerts.length ? MessageSquareDot : Download}
          aria-label={`Review activity and updates, ${total} pending`}
        >
          {progress === null ? total : `${progress}%`}
        </Button>
      </PopoverTrigger>
      <PopoverContent align="end" side={popoverSide} size="md" kind="list">
        <div className="flex max-h-80 flex-col gap-1 overflow-y-auto">
          <Text size="control" weight="semibold" className="px-2 py-1">
            Needs attention
          </Text>
          {(available || failure) && (
            <NavRow
              onClick={() => {
                setOpen(false);
                if (failure && !update.version) void checkSelfUpdate();
                else
                  navigate(routes.update, {
                    state: { from: here.pathname + here.search + here.hash },
                  });
              }}
            >
              {failure && !update.version ? <RotateCw /> : <Download />}
              <NavRowLabel className="flex-1">
                {failure && !update.version ? "Retry update check" : label}
              </NavRowLabel>
              {update.version && (
                <Text tone="muted" size="meta">
                  {update.version}
                </Text>
              )}
            </NavRow>
          )}
          {alerts.map((a) => (
            <NavRow
              key={a.route}
              onClick={() => {
                setOpen(false);
                revealDestination(a.route, openView);
              }}
            >
              {a.failed ? <AlertCircle /> : <MessageSquareDot />}
              <NavRowLabel className="flex-1">{a.title}</NavRowLabel>
              <Text size="meta" tone="muted">
                {a.failed ? "Send failed" : "Unread"}
              </Text>
            </NavRow>
          ))}
        </div>
      </PopoverContent>
    </Popover>
  );
}
