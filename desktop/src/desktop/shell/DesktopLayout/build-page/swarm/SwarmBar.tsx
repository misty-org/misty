import { useEffect } from "react";
import { Network } from "lucide-react";
import { Button, ComposerStatusRow } from "@misty/ui";
import { COORDINATOR, resumeSwarm } from "@misty/work/build/swarms";
import { useCurrentDeviceId } from "@/features/account/remote_devices";
import type { BuildThread } from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { chatHost } from "@/desktop/shell/DesktopLayout/build-page/list/chat_facts";
import { takeFirstMessage, useFirstMessage } from "./start_swarm";
import { openSwarmTool, useSwarmView } from "./swarm_part";
import { counted, swarmLine } from "./swarm_words";
import { useChatSwarm, useSwarmAction, type ChatSwarm } from "./use_swarms";

/** The swarm of this chat, over its message box. It also sends the message that starts a new one. */
export function SwarmBar({
  thread,
  canAct,
  onSend,
}: {
  thread: BuildThread;
  canAct: boolean;
  onSend(text: string): void;
}) {
  const host = chatHost(thread, useCurrentDeviceId());
  const place = useChatSwarm(thread.id, host);
  const first = useFirstMessage(thread.id);
  const starts = Boolean(first) && canAct && place?.part === COORDINATOR;
  useEffect(() => {
    if (!starts) return;
    const text = takeFirstMessage(thread.id);
    if (!text) return;
    useSwarmView.setState({ view: "plan" });
    onSend(text);
    // Only once for a message, whatever else changes meanwhile.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [starts, thread.id]);
  return place ? <Bar place={place} canAct={canAct} /> : null;
}

function Bar({ place, canAct }: { place: ChatSwarm; canAct: boolean }) {
  const { host, swarm: id, brief, part } = place;
  const { busy, act } = useSwarmAction(host);
  const plans = part === COORDINATOR;
  const line = swarmLine(brief);
  return (
    <ComposerStatusRow
      icon={Network}
      label={plans ? "Swarm" : `Part of ${brief.title}`}
      actions={
        <>
          {canAct && (brief.state === "paused" || brief.state === "stopped") ? (
            brief.at_limit ? (
              <Button size="sm" variant="quiet" onClick={() => openSwarmTool("settings")}>
                Raise limit
              </Button>
            ) : (
              <Button
                size="sm"
                variant="quiet"
                disabled={busy}
                onClick={() => void act(() => resumeSwarm({ swarm: id }, host))}
              >
                Let it go on
              </Button>
            )
          ) : null}
          {brief.needs_you && !brief.at_limit ? (
            <Button size="sm" variant="quiet" onClick={() => openSwarmTool("asks")}>
              {`${counted(brief.needs_you, "thing")} for you`}
            </Button>
          ) : null}
          <Button size="sm" variant="quiet" onClick={() => openSwarmTool("plan")}>
            Show
          </Button>
        </>
      }
    >
      {brief.state === "running" || !brief.why ? line : [brief.why, line].join(" ")}
    </ComposerStatusRow>
  );
}
