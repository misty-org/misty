import { Button, Text, notify } from "@misty/ui";
import { channelHostingAPI, useChannelDevicesStore, useHostedRunsStore } from "./channel_hosting";
import { stopHostedRunsForChannel, stopThreadTurn } from "./thread_runner";

export function HostedRunNotice({ channelId }: { channelId: string }) {
  const runs = useHostedRunsStore((state) => state.runs);
  const hosted = Object.values(runs).filter((run) => run.channelId === channelId);
  if (hosted.length === 0) return null;

  const current = hosted[0]!;
  const turnOffHosting = async () => {
    stopHostedRunsForChannel(channelId);
    try {
      const updated = await channelHostingAPI.setHosting(current.spaceId, channelId, {
        take_runs: false,
        hosting_mode: useChannelDevicesStore.getState().hostingModeFor(channelId),
      });
      useChannelDevicesStore.getState().setResult(channelId, updated);
      notify({ message: "Hosting turned off for this channel." });
    } catch {
      notify({ message: "Couldn't turn off hosting for this channel.", tone: "error" });
    }
  };

  return (
    <div
      role="status"
      className="flex items-center justify-between gap-2 border-b border-border/60 bg-muted/30 px-3 py-1.5"
    >
      <Text size="meta" tone="muted" className="min-w-0 flex-1">
        Hosting {current.requesterName}&apos;s run on this computer
        {hosted.length > 1 ? ` (+${hosted.length - 1} more)` : ""}
      </Text>
      <div className="flex items-center gap-1.5 shrink-0">
        <Button
          type="button"
          variant="quiet"
          size="sm"
          onClick={() =>
            stopThreadTurn({
              spaceId: current.spaceId,
              channelId: current.channelId,
              projectId: "",
              threadId: current.threadId,
              agentId: "",
            })
          }
        >
          Stop
        </Button>
        <Button type="button" variant="quiet" size="sm" onClick={() => void turnOffHosting()}>
          Turn off hosting
        </Button>
      </div>
    </div>
  );
}
