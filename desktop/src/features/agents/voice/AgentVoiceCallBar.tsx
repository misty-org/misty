import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { Badge, Button, Progress, Text, notify } from "@misty/ui";
import { itemList } from "@misty/work/turns/turn_items";
import type { GlobalAiMessage } from "@/features/agents/transcript";
import { useTurnItems } from "@/features/agents/turns/turn_items_store";
import {
  executeApproveProposal,
  executeDeclineProposal,
  proposalGrantsPermission,
} from "@/features/agents/proposals/agent_proposal_actions";
import { useAgentProposalsStore } from "@/features/agents/proposals/agent_proposals_store";
import { openSettings } from "@/features/settings";
import { useSavedInputDevice, useSavedSpeaker } from "@/shared/lib/audio_devices";
import { downloadModel, useModelDownload } from "@/native/speech_models";
import { invoke } from "@/native/invoke";
import { createHooks } from "@/shared/lib/seams";
import { callModelId, readCallHearing, understand } from "./call_speech_model";
import { openCallEar, type CallEar } from "./call_ear";
import { takeMicrophone } from "./call_microphone";
import { CallVoice } from "./call_voice";
import { useSavedCallVoice, type VoiceChoice } from "./call_voice_setting";
import { answerToProposal, briefOf, isEcho, openingOf, wordsHeard } from "./call_words";
import { VoiceCallControls } from "./VoiceCallControls";

interface Caption {
  id: string;
  speaker: string;
  text: string;
}

type Phase = "off" | "connecting" | "no-model" | "no-program" | "on";

const callRequests = createHooks<[conversationId: string]>();

/** Starts a voice call with the agent of an open chat. Its `AgentVoiceCallBar` takes it from there. */
export const startVoiceCall = (conversationId: string) => callRequests.run(conversationId);

const isLive = (message: GlobalAiMessage) =>
  message.state === "pending" || message.state === "streaming";

const failure = (cause: unknown, fallback: string) =>
  typeof cause === "string"
    ? cause
    : cause instanceof Error && cause.message
      ? cause.message
      : fallback;

/** What a call holds while it goes on. */
interface OpenCall {
  ear?: CallEar;
  voice?: CallVoice;
  release?(): void;
}

/**
 * A voice call with a chat's agent, above its message box. It listens the whole time, sends what
 * was said once the person stops talking, and says the short version of each reply. Talking over it
 * makes it stop. It shows nothing until a call starts.
 */
export function AgentVoiceCallBar({
  conversationId,
  botId,
  agentName,
  messages,
  disabled = false,
  onSendMessage,
}: {
  conversationId: string;
  botId?: string;
  agentName: string;
  messages?: readonly GlobalAiMessage[];
  disabled?: boolean;
  onSendMessage(text: string): unknown;
}) {
  const [phase, setPhase] = useState<Phase>("off");
  const [hearing, setHearing] = useState(false);
  const [speaking, setSpeaking] = useState(false);
  const [muted, setMuted] = useState(false);
  const [silent, setSilent] = useState(false);
  const [voices, setVoices] = useState<VoiceChoice[]>([]);
  const [captions, setCaptions] = useState<Caption[]>([]);
  const download = useModelDownload();

  const call = useRef<OpenCall | null>(null);
  /** What was understood but not sent yet, because the person went on talking. */
  const heard = useRef({ words: "", overAgent: false, understanding: 0, talking: false });
  const outbox = useRef({ words: [] as string[], sending: false });
  /** The turn being spoken: its first sentence is said while it works, its answer at the end. */
  const turn = useRef<{ key: string; opening?: string; done: boolean }>({ key: "", done: true });
  const lastSaid = useRef("");
  /** The person asked for the speech model, and the call starts once it is here. */
  const callAfterDownload = useRef(false);
  const silentRef = useRef(silent);
  silentRef.current = silent;

  const pendingProposals = useAgentProposalsStore(
    useShallow((s) =>
      s.proposals.filter((p) => p.conversationId === conversationId && p.status === "pending"),
    ),
  );
  const nextProposal = pendingProposals[0];

  const latest = useMemo(
    () => [...(messages ?? [])].reverse().find((message) => message.role === "assistant"),
    [messages],
  );
  const items = useTurnItems(phase === "on" ? latest?.invocationId : undefined);

  const addCaption = useCallback((speaker: string, text: string) => {
    if (!text) return;
    setCaptions((shown) => [...shown, { id: crypto.randomUUID(), speaker, text }].slice(-6));
  }, []);

  const say = useCallback(
    (speaker: string, text: string) => {
      if (!text) return;
      addCaption(speaker, text);
      if (silentRef.current) return;
      lastSaid.current = `${lastSaid.current} ${text}`.slice(-1200);
      call.current?.voice?.say(text);
    },
    [addCaption],
  );

  // Says the first sentence of a turn while it works, and the short version of its answer.
  useEffect(() => {
    if (phase !== "on" || !latest) return;
    const key = latest.invocationId ?? latest.id;
    if (turn.current.key !== key) turn.current = { key, done: false };
    const current = turn.current;
    if (current.done) return;
    const written = itemList(items).flatMap((item) =>
      item.type === "assistant_message" && !item.parentId && item.text.trim() ? [item.text] : [],
    );
    const replies = written.length ? written : latest.content.trim() ? [latest.content] : [];
    if (isLive(latest)) {
      if (current.opening !== undefined || !replies.length) return;
      const opening = openingOf(replies[0]!, replies.length > 1);
      if (!opening) return;
      current.opening = opening;
      say(agentName, opening);
      return;
    }
    current.done = true;
    if (latest.state === "canceled") return;
    if (latest.state === "failed") {
      say("Misty", `${agentName} couldn’t finish that. The chat says why.`);
      return;
    }
    say(agentName, briefOf(replies.at(-1) ?? "", current.opening));
  }, [agentName, items, latest, phase, say]);

  const sendRef = useRef(onSendMessage);
  sendRef.current = onSendMessage;
  /** One message at a time: a chat takes no second one while it is still sending the first. */
  const send = useCallback(async (text: string) => {
    const box = outbox.current;
    box.words.push(text);
    if (box.sending) return;
    box.sending = true;
    try {
      while (box.words.length) {
        await sendRef.current(box.words.splice(0).join(" "));
        // The chat is free again once it has drawn that the message went out.
        await new Promise((resolve) => setTimeout(resolve, 80));
      }
    } catch (cause) {
      notify({ tone: "error", message: failure(cause, "Your message wasn’t sent.") });
    } finally {
      box.sending = false;
    }
  }, []);

  const take = (text: string, overAgent: boolean) => {
    addCaption("You", text);
    const answer = nextProposal && answerToProposal(text);
    if (!nextProposal || !answer) {
      void send(text);
      return;
    }
    const onSendFollowup = (message: string) => void send(message);
    const failed = (cause: unknown) =>
      notify({ tone: "error", message: failure(cause, "That couldn’t be answered.") });
    if (answer === "decline") {
      void executeDeclineProposal(nextProposal, { onSendFollowup })
        .then(() => say("Misty", `Declined ${nextProposal.title}.`))
        .catch(failed);
      return;
    }
    // What changes what an agent may do is approved by a click, never by voice.
    if (proposalGrantsPermission(nextProposal)) {
      say("Misty", "That one changes what the agent may do, so it needs a click.");
      return;
    }
    // The agent's own voice must never be able to approve what it asked for.
    if (overAgent) {
      say("Misty", "I heard that over the agent’s voice. Please say it again.");
      return;
    }
    void executeApproveProposal(nextProposal, { botId, onSendFollowup })
      .then((ok) => {
        if (ok) say("Misty", `Approved ${nextProposal.title}.`);
      })
      .catch(failed);
  };
  const takeRef = useRef(take);
  takeRef.current = take;

  /** Sends what was understood, unless the person is still talking or there is more to understand. */
  const settle = useCallback(() => {
    const now = heard.current;
    if (now.talking || now.understanding) return;
    const { words, overAgent } = now;
    now.words = "";
    now.overAgent = false;
    const voice = call.current?.voice;
    if (!words || (overAgent && isEcho(words, lastSaid.current))) {
      voice?.goOn();
      return;
    }
    voice?.stop();
    lastSaid.current = "";
    takeRef.current(words, overAgent);
  }, []);

  const endCall = useCallback(() => {
    callAfterDownload.current = false;
    const ending = call.current;
    call.current = null;
    ending?.ear?.close();
    ending?.voice?.close();
    ending?.release?.();
    heard.current = { words: "", overAgent: false, understanding: 0, talking: false };
    outbox.current.words = [];
    lastSaid.current = "";
    setPhase("off");
    setHearing(false);
    setSpeaking(false);
  }, []);

  useEffect(() => endCall, [endCall]);

  const startCall = async () => {
    if (call.current) return;
    if (disabled) {
      notify({ message: `${agentName} can’t take a call right now.` });
      return;
    }
    const mine: OpenCall = {};
    call.current = mine;
    const over = () => call.current !== mine;
    setCaptions([]);
    setMuted(false);
    setPhase("connecting");
    try {
      const ready = await readCallHearing();
      if (over()) return;
      if (ready.state !== "ready") {
        call.current = null;
        setPhase(ready.state);
        return;
      }
      const release = await takeMicrophone();
      if (over()) {
        release?.();
        return;
      }
      if (!release) {
        endCall();
        notify({ message: "Dictation or another call is using the microphone." });
        return;
      }
      mine.release = release;
      await Promise.all([
        useSavedCallVoice.getState().load(),
        useSavedInputDevice.getState().load(),
        useSavedSpeaker.getState().load(),
      ]);
      if (over()) return;
      const voice = new CallVoice({
        speaker: useSavedSpeaker.getState().value,
        voice: () => useSavedCallVoice.getState().value,
        onChange: (next) => {
          if (!over()) setSpeaking(next);
        },
        onError: (message) => {
          if (!over()) notify({ tone: "error", message });
        },
      });
      mine.voice = voice;
      let line: Promise<void> = Promise.resolve();
      const ear = await openCallEar({
        microphone: useSavedInputDevice.getState().value,
        guarded: () => voice.audible,
        onStart: () => {
          if (over()) return;
          heard.current.talking = true;
          if (voice.audible) heard.current.overAgent = true;
          voice.hold();
          setHearing(true);
        },
        onSpeech: (samples) => {
          if (over()) return;
          const now = heard.current;
          now.talking = false;
          now.understanding += 1;
          setHearing(false);
          line = line.then(async () => {
            try {
              const text = await understand(samples, ready.language);
              if (!over()) now.words = `${now.words} ${wordsHeard(text)}`.trim();
            } catch (cause) {
              if (!over()) {
                notify({ tone: "error", message: failure(cause, "That couldn’t be understood.") });
              }
            } finally {
              now.understanding -= 1;
              if (!over()) settle();
            }
          });
        },
        onLost: () => {
          if (over()) return;
          endCall();
          notify({ tone: "error", message: "The microphone was disconnected, so the call ended." });
        },
      });
      if (over()) {
        ear.close();
        return;
      }
      mine.ear = ear;
      // Only what is said from now on is spoken.
      turn.current = {
        key: latestRef.current?.invocationId ?? latestRef.current?.id ?? "",
        opening: "",
        done: !latestRef.current || !isLive(latestRef.current),
      };
      setPhase("on");
      void invoke<VoiceChoice[]>("voice_call_voices")
        .then(setVoices)
        .catch(() => undefined);
    } catch (cause) {
      if (over()) return;
      endCall();
      notify({
        tone: "error",
        message:
          cause instanceof DOMException
            ? "Misty couldn’t use the microphone. Check that it may in your computer’s settings."
            : failure(cause, "The call couldn’t start."),
      });
    }
  };

  const latestRef = useRef(latest);
  latestRef.current = latest;
  const startCallRef = useRef(startCall);
  startCallRef.current = startCall;
  useEffect(
    () =>
      callRequests.listen((id) => {
        if (id === conversationId) void startCallRef.current();
      }),
    [conversationId],
  );

  const getModel = () => {
    callAfterDownload.current = true;
    void downloadModel(callModelId()).then(
      () => {
        if (callAfterDownload.current) void startCallRef.current();
      },
      (cause: unknown) =>
        notify({ tone: "error", message: failure(cause, "The speech model didn’t download.") }),
    );
  };

  if (phase === "off") return null;

  const setUp = phase === "no-model" || phase === "no-program";
  const state =
    phase === "connecting"
      ? "Connecting"
      : hearing
        ? "Hearing you"
        : speaking
          ? "Speaking"
          : muted
            ? "Muted"
            : "Listening";

  return (
    <div className="mb-2 flex flex-col gap-2 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-tone-green/40 bg-row-hover p-2.5">
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          {setUp ? null : <Badge tone="green">{state}</Badge>}
          <Text size="caption" weight="medium" wrap={setUp}>
            {phase === "no-model"
              ? "To understand you, calls need a speech model on this computer (142 MB, once)."
              : phase === "no-program"
                ? "To understand you, calls need whisper-cli on this computer. Install whisper-cpp, then call again."
                : `Voice call with ${agentName}`}
          </Text>
          {phase === "on" && nextProposal ? (
            <Badge tone="amber">
              {proposalGrantsPermission(nextProposal)
                ? "Say “decline” or click Approve"
                : "Say “approve” or “decline”"}
            </Badge>
          ) : null}
        </div>
        {setUp ? (
          <div className="flex shrink-0 items-center gap-1.5">
            {phase === "no-model" ? (
              <Button size="sm" variant="primary" disabled={Boolean(download)} onClick={getModel}>
                {download ? "Downloading" : "Download"}
              </Button>
            ) : null}
            <Button
              size="sm"
              onClick={() => {
                endCall();
                openSettings("voice-transcription", "Speech models");
              }}
            >
              {phase === "no-model" ? "Other models" : "Open Hub"}
            </Button>
            <Button size="sm" variant="quiet" onClick={endCall}>
              Not now
            </Button>
          </div>
        ) : (
          <VoiceCallControls
            connected={phase === "on"}
            voices={voices}
            muted={muted}
            silent={silent}
            onMute={() => {
              const next = !muted;
              setMuted(next);
              setHearing(false);
              call.current?.ear?.mute(next);
              heard.current.talking = false;
              settle();
            }}
            onSilence={() => {
              setSilent(!silent);
              if (!silent) call.current?.voice?.stop();
            }}
            onEnd={endCall}
          />
        )}
      </div>

      {phase === "no-model" && download ? <Progress value={download.progress ?? 0} /> : null}

      {!setUp && captions.length > 0 ? (
        <div className="flex max-h-24 flex-col gap-0.5 overflow-y-auto rounded-[var(--radius-sm)] bg-[var(--workbench-background)] px-2.5 py-1.5">
          {captions.map((caption) => (
            <Text
              key={caption.id}
              size="caption"
              tone={caption.speaker === "You" ? "default" : "muted"}
              wrap
            >
              <strong>{caption.speaker}:</strong> {caption.text}
            </Text>
          ))}
        </div>
      ) : null}
    </div>
  );
}
