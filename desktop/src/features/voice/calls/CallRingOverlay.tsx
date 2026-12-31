import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Phone, PhoneOff, Video } from "lucide-react";
import { Button, Surface, Text, ViewportLayer, notify } from "@misty-ui/desktop";
import { onRealtimeMessage } from "@/api/realtime/realtimeExtras";
import { ChatAvatar, conversationPath, spacesAPI } from "@/features/spaces";
import {
  clearOutgoingCallRingById,
  noteOutgoingCallRing,
  takeOutgoingCallRing,
} from "@/shared/lib/callRingState";
import { useSignedInUserId } from "@/shared/lib/signedInAccount";
import { useDoNotDisturb } from "@/shared/lib/doNotDisturb";
import { voicePath } from "@/shared/lib/voicePath";
import { useCallStore } from "@misty/work/calls/callStore";
import { joinVoiceChannel } from "@misty/work/calls/voiceChannels";

export interface IncomingCallRing {
  ring_id: string;
  space_id: string;
  conversation_id: string;
  conversation_name: string;
  group: boolean;
  caller_user_id: string;
  caller_name: string;
  video: boolean;
}

export { noteOutgoingCallRing };

export function cancelOutgoingCallRing(spaceId: string, conversationId: string) {
  const ringId = takeOutgoingCallRing(spaceId, conversationId);
  if (!ringId) return;
  void spacesAPI.respondCallRing(spaceId, conversationId, ringId, "cancel").catch(() => undefined);
}

export function CallRingOverlay() {
  const navigate = useNavigate();
  const userId = useSignedInUserId();
  const [incoming, setIncoming] = useState<IncomingCallRing | null>(null);
  const [answering, setAnswering] = useState(false);

  useEffect(() => {
    const stopRing = onRealtimeMessage("call.ring", (payload) => {
      if (useDoNotDisturb.getState().value) return;
      const ring: IncomingCallRing = {
        ring_id: String(payload.ring_id ?? ""),
        space_id: String(payload.space_id ?? ""),
        conversation_id: String(payload.conversation_id ?? ""),
        conversation_name: String(payload.conversation_name ?? ""),
        group: Boolean(payload.group),
        caller_user_id: String(payload.caller_user_id ?? ""),
        caller_name: String(payload.caller_name ?? "Someone"),
        video: Boolean(payload.video),
      };
      if (!ring.ring_id || !ring.space_id || !ring.conversation_id) return;
      setIncoming(ring);
    });
    const stopEnded = onRealtimeMessage("call.ring_ended", (payload) => {
      const endedId = String(payload.ring_id ?? "");
      setIncoming((current) => (current?.ring_id === endedId ? null : current));
      clearOutgoingCallRingById(endedId);
    });
    const stopMoved = onRealtimeMessage("call.moved", (payload) => {
      const spaceId = String(payload.space_id ?? "");
      const toChannelId = String(payload.to_channel_id ?? "");
      const toChannelName = String(payload.to_channel_name ?? "Voice channel");
      if (!spaceId || !toChannelId || !userId) return;
      useCallStore.getState().leave();
      void joinVoiceChannel({ spaceId, channelId: toChannelId, name: toChannelName }, userId)
        .then(() => {
          navigate(voicePath(spaceId, toChannelId));
          notify({ message: `Moved to ${toChannelName}.` });
        })
        .catch(() =>
          notify({ message: `Could not join ${toChannelName} after move.`, tone: "error" }),
        );
    });
    const stopDeafened = onRealtimeMessage("call.deafened", (payload) => {
      if (!payload.deafened) return;
      const audio = useCallStore.getState().audio;
      if (audio && !audio.deafened) audio.toggleDeafen();
      notify({ message: "You were deafened by a moderator." });
    });
    return () => {
      stopRing();
      stopEnded();
      stopMoved();
      stopDeafened();
    };
  }, [navigate, userId]);

  // Gentle synthesized ringtone while incoming ring is displayed.
  useEffect(() => {
    if (!incoming) return;
    let ctx: AudioContext | null = null;
    const chime = () => {
      try {
        ctx ??= new AudioContext();
        const now = ctx.currentTime;
        for (const [offset, freq] of [
          [0, 523.25],
          [0.18, 659.25],
        ] as const) {
          const osc = ctx.createOscillator();
          const gain = ctx.createGain();
          osc.type = "sine";
          osc.frequency.setValueAtTime(freq, now + offset);
          gain.gain.setValueAtTime(0.001, now + offset);
          gain.gain.exponentialRampToValueAtTime(0.08, now + offset + 0.03);
          gain.gain.exponentialRampToValueAtTime(0.001, now + offset + 0.25);
          osc.connect(gain);
          gain.connect(ctx.destination);
          osc.start(now + offset);
          osc.stop(now + offset + 0.26);
        }
      } catch {
        // AudioContext unavailable
      }
    };
    chime();
    const timer = window.setInterval(chime, 2400);
    return () => {
      window.clearInterval(timer);
      void ctx?.close().catch(() => undefined);
    };
  }, [incoming]);

  if (!incoming) return null;

  const decline = async () => {
    const ring = incoming;
    setIncoming(null);
    await spacesAPI
      .respondCallRing(ring.space_id, ring.conversation_id, ring.ring_id, "decline")
      .catch(() => undefined);
  };

  const accept = async (withVideo: boolean) => {
    if (!userId || answering) return;
    const ring = incoming;
    setAnswering(true);
    try {
      await spacesAPI
        .respondCallRing(ring.space_id, ring.conversation_id, ring.ring_id, "answer")
        .catch(() => undefined);
      setIncoming(null);
      const chatPath = conversationPath(ring.space_id, { id: ring.conversation_id });
      await joinVoiceChannel(
        {
          spaceId: ring.space_id,
          channelId: ring.conversation_id,
          name: ring.group ? ring.conversation_name : ring.caller_name,
          chatPath,
        },
        userId,
        { video: withVideo },
      );
      navigate(chatPath);
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not answer call.",
        tone: "error",
      });
    } finally {
      setAnswering(false);
    }
  };

  return (
    <ViewportLayer
      layer="blocking-popup"
      className="pointer-events-none fixed inset-x-0 top-4 flex justify-center px-4"
    >
      <Surface
        tone="card"
        radius="xl"
        className="pointer-events-auto flex w-full max-w-sm items-center justify-between gap-3 border border-edge-strong p-3.5 shadow-lg"
      >
        <div className="flex min-w-0 items-center gap-3">
          <ChatAvatar id={incoming.caller_user_id} name={incoming.caller_name} size="lg" />
          <div className="flex min-w-0 flex-col">
            <Text size="control" weight="semibold" tone="bright">
              {incoming.caller_name}
            </Text>
            <Text size="caption" tone="muted">
              {incoming.group
                ? `Calling ${incoming.conversation_name}`
                : incoming.video
                  ? "Incoming video call"
                  : "Incoming voice call"}
            </Text>
          </div>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          <Button
            type="button"
            variant="danger"
            size="sm"
            icon={PhoneOff}
            disabled={answering}
            onClick={() => void decline()}
          >
            Decline
          </Button>
          <Button
            type="button"
            variant="primary"
            size="sm"
            icon={incoming.video ? Video : Phone}
            disabled={answering}
            onClick={() => void accept(incoming.video)}
          >
            Answer
          </Button>
        </div>
      </Surface>
    </ViewportLayer>
  );
}
