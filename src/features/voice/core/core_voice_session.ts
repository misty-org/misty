import { Track, type Room } from "livekit-client";
import { notify } from "@misty/ui";
import {
  channelHostingAPI,
  resolveChannelDevice,
} from "@/features/agents/channel-threads/channel_hosting";
import { thisComputerDeviceId } from "@/features/agents/personal/use_agents_store";
import { sendThreadMessage } from "@/features/agents/channel-threads/thread_runner";
import { loadChannel, loadThread, useThreadStore } from "@/features/agents/channel-threads/thread_store";
import type { ThreadPlace } from "@/features/agents/channel-threads/thread_types";
import {
  hubAPI,
  hubSpeechToken,
  hubTranscriptionToken,
  scribeRealtimeUrl,
  type SpaceHub,
  type SpaceHubMessage,
} from "@/features/spaces";
import {
  acquireCoreVoiceTurn,
  coreVoiceStatusOf,
  releaseCoreVoiceTurn,
  setCoreVoiceTurnState,
  useCoreVoiceStore,
  type QueuedSpokenReport,
} from "./core_voice_store";
import {
  CORE_AUDIO_TRACK_NAME,
  openCoreSpeechStream,
  type CoreSpeechStream,
} from "./core_voice_tts";

const requesterOf = (item: QueuedSpokenReport) =>
  item.report.requestedByUserId || item.report.requestedBy;

export function reportsToSpeak(
  messages: readonly SpaceHubMessage[],
  spaceId: string,
  userId: string,
  since: number,
  heard: ReadonlySet<string>,
): QueuedSpokenReport[] {
  return messages.flatMap((message) => {
    const report = message.meta?.report;
    if (!report || heard.has(report.taskId)) return [];
    if (report.requestedByUserId !== userId) return [];
    if (Date.parse(message.created_at) < since) return [];
    return [{ spaceId, content: message.content, report }];
  });
}

export function shouldSpeakReportInCall(
  report: QueuedSpokenReport,
  channelId: string,
  presentUserIds: ReadonlySet<string>,
): boolean {
  const status = coreVoiceStatusOf(channelId);
  if (status.state !== "deafened") return false;
  const requester = requesterOf(report);
  if (!requester) return false;
  return presentUserIds.has(requester);
}

async function askHub(
  spaceId: string,
  hub: SpaceHub,
  text: string,
  signal: AbortSignal,
): Promise<string> {
  const channel = {
    spaceId,
    channelId: hub.conversation_id,
    projectId: "",
    agentId: hub.agent_id,
  };
  await loadChannel(channel);
  const thread = useThreadStore
    .getState()
    .channels[hub.conversation_id]?.threads.find((item) => item.main);
  if (!thread) throw new Error("Hub's chat isn't available.");
  const place: ThreadPlace = { ...channel, threadId: thread.id };
  await loadThread(place);
  const before = lastSeq(place.threadId);
  const [devices, ownDevice] = await Promise.all([
    channelHostingAPI.devices(spaceId, hub.conversation_id).catch(() => ({ devices: [] })),
    thisComputerDeviceId().catch(() => null),
  ]);
  const route = resolveChannelDevice(devices, undefined, ownDevice);
  const sent = await sendThreadMessage(
    place,
    hub.agent_id,
    text,
    route.status === "selected" ? { targetDeviceId: route.device.id } : undefined,
  );
  return answerAfter(place.threadId, sent.message?.seq ?? before, signal);
}

const lastSeq = (threadId: string) =>
  Math.max(0, ...(useThreadStore.getState().threads[threadId]?.messages.map((m) => m.row.seq) ?? []));

function answerAfter(threadId: string, seq: number, signal: AbortSignal): Promise<string> {
  return new Promise((resolve) => {
    const read = () =>
      useThreadStore
        .getState()
        .threads[threadId]?.messages.find((m) => m.row.seq > seq && m.turn?.done)?.turn?.message
        .content;
    const finish = (answer: string) => {
      unsubscribe();
      signal.removeEventListener("abort", abandon);
      resolve(answer.trim());
    };
    const abandon = () => finish("");
    const unsubscribe = useThreadStore.subscribe(() => {
      const answer = read();
      if (answer !== undefined) finish(answer);
    });
    signal.addEventListener("abort", abandon);
  });
}

const listeningLimitMs = 60_000;
const spokenLimit = 1500;

export interface CoreVoiceSessionOptions {
  spaceId: string;
  channelId: string;
  userId: string;
  speechModel: string;
  room: Room | null;
  getPresentUserIds: () => Set<string>;
}

export class CoreVoiceSession {
  private opts: CoreVoiceSessionOptions;
  private listeningLimit: ReturnType<typeof setTimeout> | null = null;
  private scribeWs: WebSocket | null = null;
  private micStream: MediaStream | null = null;
  private audioCtx: AudioContext | null = null;
  private speech: CoreSpeechStream | null = null;
  private abort: AbortController | null = null;
  private transcript = "";
  private active = false;
  private speaking = false;
  private reporting = false;

  constructor(opts: CoreVoiceSessionOptions) {
    this.opts = opts;
  }

  updateOptions(next: Partial<CoreVoiceSessionOptions>) {
    this.opts = { ...this.opts, ...next };
  }

  /**
   * Hotkey pressed:
   * - If Core is speaking: interrupt immediately and deafen.
   * - If currently listening: finish listening and send transcript to Core.
   * - Otherwise: acquire Core's turn and start listening to this user's own mic.
   */
  async toggleHotkey(): Promise<void> {
    if (this.speaking) {
      this.interruptSpeech();
      releaseCoreVoiceTurn(this.opts.spaceId, this.opts.channelId);
      return;
    }
    if (this.active) {
      await this.finishListening();
      return;
    }
    await this.startListening();
  }

  interruptSpeech() {
    this.speaking = false;
    this.abort?.abort();
    this.abort = null;
    if (this.speech) {
      const track = this.speech.mediaStreamTrack;
      if (track && this.opts.room) {
        void this.opts.room.localParticipant.unpublishTrack(track).catch(() => undefined);
      }
      this.speech.stop();
      this.speech = null;
    }
  }

  async startListening(): Promise<void> {
    acquireCoreVoiceTurn(this.opts.spaceId, this.opts.channelId);
    const status = coreVoiceStatusOf(this.opts.channelId);
    if (status.holderUserId && status.holderUserId !== this.opts.userId) {
      // Another member holds the turn; server queued us and sent core.voice.busy.
      return;
    }
    this.active = true;
    this.transcript = "";
    try {
      const { token } = await hubTranscriptionToken(this.opts.spaceId);
      this.listeningLimit = setTimeout(() => void this.finishListening(), listeningLimitMs);
      const ws = new WebSocket(scribeRealtimeUrl(token, this.opts.speechModel));
      this.scribeWs = ws;
      ws.onmessage = (event) => {
        try {
          const data = JSON.parse(String(event.data)) as {
            text?: string;
            message_type?: string;
          };
          if (
            typeof data.text === "string" &&
            data.text.trim() &&
            (data.message_type === "committed_transcript" || !data.message_type)
          ) {
            this.transcript = `${this.transcript} ${data.text.trim()}`.trim();
          }
        } catch {
          // ignore
        }
      };

      if (typeof navigator !== "undefined" && navigator.mediaDevices?.getUserMedia) {
        const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
        this.micStream = stream;
        const ctx = new AudioContext({ sampleRate: 16_000 });
        this.audioCtx = ctx;
        const source = ctx.createMediaStreamSource(stream);
        const processor = ctx.createScriptProcessor(4096, 1, 1);
        processor.onaudioprocess = (ev) => {
          if (ws.readyState !== WebSocket.OPEN) return;
          const input = ev.inputBuffer.getChannelData(0);
          const pcm = new Int16Array(input.length);
          for (let i = 0; i < input.length; i += 1) {
            const s = Math.max(-1, Math.min(1, input[i]!));
            pcm[i] = s < 0 ? s * 0x8000 : s * 0x7fff;
          }
          const bytes = new Uint8Array(pcm.buffer);
          let bin = "";
          for (let i = 0; i < bytes.length; i += 1) bin += String.fromCharCode(bytes[i]!);
          ws.send(JSON.stringify({ message_type: "input_audio_chunk", audio_base_64: btoa(bin) }));
        };
        source.connect(processor);
        processor.connect(ctx.destination);
      }
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Couldn't start listening",
        tone: "error",
      });
      this.stopMic();
      this.active = false;
      releaseCoreVoiceTurn(this.opts.spaceId, this.opts.channelId);
    }
  }

  private stopMic() {
    if (this.listeningLimit) clearTimeout(this.listeningLimit);
    this.listeningLimit = null;
    try {
      this.scribeWs?.close();
    } catch {
      // ignore
    }
    this.scribeWs = null;
    this.micStream?.getTracks().forEach((t) => t.stop());
    this.micStream = null;
    void this.audioCtx?.close().catch(() => undefined);
    this.audioCtx = null;
  }

  async finishListening(): Promise<void> {
    this.active = false;
    this.stopMic();
    const spoken = this.transcript.trim();
    this.transcript = "";
    if (!spoken) {
      releaseCoreVoiceTurn(this.opts.spaceId, this.opts.channelId);
      return;
    }
    await this.handleSpokenRequest(spoken);
  }

  async handleSpokenRequest(spoken: string): Promise<void> {
    const { spaceId, channelId } = this.opts;
    setCoreVoiceTurnState(spaceId, channelId, "thinking");
    const controller = new AbortController();
    this.abort = controller;

    try {
      const hub = await hubAPI.get(spaceId);
      if (!hub.enabled || !hub.conversation_id) return;
      const answer = await askHub(spaceId, hub, spoken, controller.signal);
      if (answer) await this.speak(hub, answer);
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Hub couldn't answer",
        tone: "error",
      });
    } finally {
      this.abort = null;
      this.speaking = false;
      releaseCoreVoiceTurn(spaceId, channelId);
      void this.maybeSpeakNextReport();
    }
  }

  private async speak(hub: SpaceHub, text: string) {
    const { spaceId, channelId } = this.opts;
    setCoreVoiceTurnState(spaceId, channelId, "speaking");
    this.speaking = true;
    const stream = await openCoreSpeechStream({
      voiceId: hub.voice_id,
      fetchToken: () => hubSpeechToken(spaceId),
    });
    this.speech = stream;
    const track = stream.mediaStreamTrack;
    if (track && this.opts.room) {
      await this.opts.room.localParticipant
        .publishTrack(track, { name: CORE_AUDIO_TRACK_NAME, source: Track.Source.Unknown })
        .catch(() => undefined);
    }
    stream.pushText(text.slice(0, spokenLimit));
    await stream.flush();
    if (track && this.opts.room) {
      await this.opts.room.localParticipant.unpublishTrack(track).catch(() => undefined);
    }
    stream.stop();
    this.speech = null;
  }

  async maybeSpeakNextReport(): Promise<void> {
    if (this.reporting || this.active || this.speaking) return;
    const store = useCoreVoiceStore.getState();
    const next = store.pendingReports[0];
    if (!next) return;
    const present = this.opts.getPresentUserIds();
    if (!shouldSpeakReportInCall(next, this.opts.channelId, present)) {
      // If requester already left the call, drop from voice queue (it remains on the Core page).
      if (!present.has(requesterOf(next))) {
        store.shiftReport();
      }
      return;
    }
    const item = store.shiftReport();
    if (!item) return;
    this.reporting = true;
    acquireCoreVoiceTurn(this.opts.spaceId, this.opts.channelId);
    setCoreVoiceTurnState(this.opts.spaceId, this.opts.channelId, "speaking");
    try {
      await this.speak(await hubAPI.get(this.opts.spaceId), item.content);
    } finally {
      this.speaking = false;
      this.reporting = false;
      releaseCoreVoiceTurn(this.opts.spaceId, this.opts.channelId);
    }
  }

  dispose() {
    this.stopMic();
    this.interruptSpeech();
  }
}
