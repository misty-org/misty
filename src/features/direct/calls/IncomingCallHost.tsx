import { lazy, Suspense, useEffect } from "react";
import { useNavigate } from "react-router-dom";
import { callEncryptionSupported } from "./call_support";
import { Phone, Video } from "lucide-react";
import { Button, HangUpGlyph, SideCard, Text, ViewportLayer, notify } from "@misty/ui";
import { useDirectUserId } from "@/features/direct/direct_account";
import { onRealtimeMessage } from "@/features/spaces";
import { dmPath, peekDm, useDms, useFriends } from "@/features/direct/direct_data";
import { isDoNotDisturb } from "@/features/direct/status_store";
import { deviceCallKey } from "./call_keys";
import { loopCallSound } from "./call_sounds";
import { CallFullscreen, CallMiniPlayer } from "./CallView";
import { AgentCallSession } from "./AgentCallSession";
import { useAgentCall } from "./agent_call_store";
import { watchSpeakerForSpeech } from "./call_devices";
import { dmOf, useCallStore } from "./call_store";
import { useMissedCalls } from "./missed_calls";

const CallSession = lazy(() =>
  import("./CallSession").then((module) => ({ default: module.CallSession })),
);

const RING_SECONDS = 30;

function readSealedKeys(value: unknown): Record<string, string> {
  if (!value || typeof value !== "object") return {};
  return Object.fromEntries(
    Object.entries(value as Record<string, unknown>).filter(
      (entry): entry is [string, string] => typeof entry[1] === "string",
    ),
  );
}

export function IncomingCallHost() {
  useEffect(() => watchSpeakerForSpeech(), []);
  const myId = useDirectUserId();
  const incoming = useCallStore((state) => state.incoming);
  const active = useCallStore((state) => state.active);
  const agentCall = useAgentCall((state) => state.call);
  const maxPeople = useCallStore((state) => state.config?.max_people ?? 8);
  const dms = useDms().data;
  const friends = useFriends().data;
  const navigate = useNavigate();

  useEffect(() => {
    useCallStore.getState().loadConfig();
    if (callEncryptionSupported()) void deviceCallKey().catch(() => undefined);
  }, []);

  useEffect(
    () =>
      onRealtimeMessage("call", (message) => {
        const dmId = typeof message.dm_id === "string" ? message.dm_id : "";
        const from = typeof message.from === "string" ? message.from : "";
        if (!dmId) return;
        const store = useCallStore.getState();
        if (message.state === "ended") {
          store.ringEnded(dmId, from);
          return;
        }
        if (message.state === "answered") {
          if (from && from === myId) store.answeredElsewhere(dmId);
          return;
        }
        if (message.state === "busy") {
          const active = store.active;
          if (!active || dmOf(active) !== dmId || !active.caller || active.answered) return;
          const dm = peekDm(dmId);
          if (dm?.kind === "group") return;
          const name = dm?.members.find((member) => member.user_id === from)?.username ?? "They";
          notify({ message: `${name} is in another call.` });
          store.leave();
          return;
        }
        if (message.state === "declined") {
          const active = store.active;
          if (!active || dmOf(active) !== dmId || !active.caller || active.answered) return;
          const dm = peekDm(dmId);
          const name = dm?.members.find((member) => member.user_id === from)?.username ?? "They";
          notify({ message: `${name} declined the call.` });
          if (dm?.kind !== "group") store.leave();
          return;
        }
        if (message.state !== "ringing" || !from || from === myId) return;
        if (!callEncryptionSupported()) return;
        if (isDoNotDisturb()) {
          useMissedCalls
            .getState()
            .miss(dmId, { from, video: message.video === true, at: Date.now() });
          return;
        }
        store.ring({
          dmId,
          from,
          video: message.video === true,
          sealedKeys: readSealedKeys(message.sealed_keys),
        });
      }),
    [myId],
  );

  const ringing = Boolean(incoming);
  const waiting = Boolean(active?.caller && !active.answered);
  useEffect(() => (ringing ? loopCallSound("ring") : undefined), [ringing]);
  useEffect(() => (waiting ? loopCallSound("ringback") : undefined), [waiting]);

  useEffect(() => {
    if (!waiting) return;
    const timer = window.setTimeout(() => {
      const call = useCallStore.getState().active;
      if (!call?.caller || call.answered) return;
      useCallStore.getState().leave();
      notify({ message: "No one answered." });
    }, RING_SECONDS * 1_000);
    return () => window.clearTimeout(timer);
  }, [waiting]);
  useEffect(() => {
    if (!incoming) return;
    const timer = window.setTimeout(
      () => {
        if (useCallStore.getState().incoming !== incoming) return;
        useCallStore.getState().ring(null);
        useMissedCalls
          .getState()
          .miss(incoming.dmId, { from: incoming.from, video: incoming.video, at: Date.now() });
      },
      (RING_SECONDS + 5) * 1_000,
    );
    return () => window.clearTimeout(timer);
  }, [incoming]);

  const callerName = incoming
    ? (dms
        ?.find((dm) => dm.id === incoming.dmId)
        ?.members.find((member) => member.user_id === incoming.from)?.username ??
      friends?.friends.find((friend) => friend.user_id === incoming.from)?.username ??
      "Someone")
    : "";

  if (!incoming && !active && !agentCall) return null;
  return (
    <>
      {agentCall && !active ? <AgentCallSession call={agentCall} /> : null}
      {active ? (
        <Suspense fallback={null}>
          <CallSession key={active.room} call={active} maxPeople={maxPeople} />
        </Suspense>
      ) : null}
      <CallFullscreen />
      <ViewportLayer layer="chrome" passthrough>
        <CallMiniPlayer />
        <div className="absolute top-12 right-0 flex flex-col items-end">
          {incoming ? (
            <SideCard label="Incoming call" className="pointer-events-auto">
              <div className="grid gap-3 p-3">
                <Text size="control" weight="semibold" tone="bright">
                  {`${callerName} is calling`}
                </Text>
                <div className="flex items-center justify-end gap-2">
                  <Button
                    variant="hang-up"
                    icon={HangUpGlyph}
                    onClick={() => useCallStore.getState().decline()}
                  >
                    Decline
                  </Button>
                  <Button
                    variant="primary"
                    icon={incoming.video ? Video : Phone}
                    disabled={Boolean(active)}
                    onClick={() => {
                      const dmId = incoming.dmId;
                      void useCallStore
                        .getState()
                        .accept()
                        .then(() => {
                          if (dmOf(useCallStore.getState().active) === dmId) navigate(dmPath(dmId));
                        });
                    }}
                  >
                    Accept
                  </Button>
                </div>
              </div>
            </SideCard>
          ) : null}
        </div>
      </ViewportLayer>
    </>
  );
}
