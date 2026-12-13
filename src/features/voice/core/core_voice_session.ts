import { Track, type Room } from "livekit-client";
import {
  coreConversation,
  corePromptFor,
  coreToolsFor,
  createDefaultCoreToolDeps,
  createTranscriptionTokens,
  orchestratorAPI,
  runCoreToolLoop,
  scribeRealtimeUrl,
  type CoreChatMessage,
  type PendingChannelCreate,
  type PendingDevicePick,
  type SpaceOrchestrator,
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

const AFFIRMATIVE = /\b(yes|yeah|yep|sure|ok|okay|do it|go ahead|create it|please)\b/i;
const NEGATIVE = /\b(no|nope|cancel|don't|stop|never mind)\b/i;

export function isSpokenApproval(text: string): "yes" | "no" | "unclear" {
  const trimmed = text.trim();
  if (!trimmed) return "unclear";
  if (NEGATIVE.test(trimmed)) return "no";
  if (AFFIRMATIVE.test(trimmed)) return "yes";
  return "unclear";
}

export function shouldSpeakReportInCall(
  report: QueuedSpokenReport,
  channelId: string,
  presentUserIds: ReadonlySet<string>,
): boolean {
  const status = coreVoiceStatusOf(channelId);
  if (status.state !== "deafened") return false;
  if (!report.report.requestedBy) return false;
  return presentUserIds.has(report.report.requestedBy);
}

export interface CoreVoiceSessionOptions {
  spaceId: string;
  channelId: string;
  userId: string;
  userName: string;
  model: string;
  speechModel: string;
  room: Room | null;
  getPresentUserIds: () => Set<string>;
}

export class CoreVoiceSession {
  private opts: CoreVoiceSessionOptions;
  private tokens = createTranscriptionTokens();
  private scribeWs: WebSocket | null = null;
  private micStream: MediaStream | null = null;
  private audioCtx: AudioContext | null = null;
  private speech: CoreSpeechStream | null = null;
  private abort: AbortController | null = null;
  private transcript = "";
  private active = false;
  private speaking = false;
  private pendingChannelCreate: {
    proposal: PendingChannelCreate;
    messages: CoreChatMessage[];
    core: SpaceOrchestrator;
  } | null = null;
  private pendingDevicePick: {
    pick: PendingDevicePick;
    messages: CoreChatMessage[];
    core: SpaceOrchestrator;
  } | null = null;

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
      const token = await this.tokens.take();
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
    } catch {
      this.stopMic();
      this.active = false;
      releaseCoreVoiceTurn(this.opts.spaceId, this.opts.channelId);
    }
  }

  private stopMic() {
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
    const { spaceId, channelId, userName } = this.opts;
    setCoreVoiceTurnState(spaceId, channelId, "thinking");
    const controller = new AbortController();
    this.abort = controller;

    try {
      // Handle pending spoken confirmation (channel create) from the same speaker.
      if (this.pendingChannelCreate) {
        const pending = this.pendingChannelCreate;
        const answer = isSpokenApproval(spoken);
        if (answer !== "unclear") {
          this.pendingChannelCreate = null;
          const deps = createDefaultCoreToolDeps(spaceId, userName);
          const toolResult =
            answer === "yes"
              ? await deps.createAgentChannel({
                  name: pending.proposal.name,
                  purpose: pending.proposal.purpose,
                  engine: pending.proposal.engine,
                })
              : { cancelled: true };
          const nextMessages: CoreChatMessage[] = [
            ...pending.messages,
            {
              role: "tool",
              tool_call_id: pending.proposal.toolCallId,
              name: "agent_channel_create",
              content: JSON.stringify(toolResult),
            },
          ];
          await this.runModelAndSpeak(pending.core, nextMessages, controller.signal);
          return;
        }
      }

      // Handle pending spoken device pick from the same speaker.
      if (this.pendingDevicePick) {
        const pending = this.pendingDevicePick;
        const lower = spoken.toLowerCase();
        const matched = pending.pick.readyDevices.find(
          (d) =>
            lower.includes(d.name.toLowerCase()) ||
            lower.includes(d.owner_name.toLowerCase()),
        );
        if (matched) {
          this.pendingDevicePick = null;
          const deps = createDefaultCoreToolDeps(spaceId, userName);
          const started = await deps.startRun({
            channelId: pending.pick.channelId,
            prompt: pending.pick.prompt,
            threadTitle: pending.pick.threadTitle,
            threadId: pending.pick.threadId,
            deviceId: matched.id,
            requestedBy: userName,
          });
          const nextMessages: CoreChatMessage[] = [
            ...pending.messages,
            {
              role: "tool",
              tool_call_id: pending.pick.toolCallId,
              name: "run_start",
              content: JSON.stringify({
                threadId: started.threadId,
                device: started.device,
                status: started.status,
              }),
            },
          ];
          await this.runModelAndSpeak(pending.core, nextMessages, controller.signal);
          return;
        }
      }

      const [core, memoriesRes, historyRes] = await Promise.all([
        orchestratorAPI.get(spaceId),
        orchestratorAPI.listMemories(spaceId).catch(() => ({ memories: [] })),
        orchestratorAPI.listMessages(spaceId).catch(() => ({ messages: [] })),
      ]);
      if (!core.enabled) {
        releaseCoreVoiceTurn(spaceId, channelId);
        return;
      }
      await orchestratorAPI.sendMessage(spaceId, spoken);
      const messages = coreConversation(
        { ...core, instructions: corePromptFor(core) },
        memoriesRes.memories ?? [],
        historyRes.messages ?? [],
        spoken,
      );
      await this.runModelAndSpeak(core, messages, controller.signal);
    } finally {
      this.abort = null;
      this.speaking = false;
      releaseCoreVoiceTurn(spaceId, channelId);
      void this.maybeSpeakNextReport();
    }
  }

  private async runModelAndSpeak(
    core: SpaceOrchestrator,
    messages: CoreChatMessage[],
    signal: AbortSignal,
  ) {
    const { spaceId, channelId, userName } = this.opts;
    const deps = createDefaultCoreToolDeps(spaceId, userName);
    const tools = coreToolsFor(core);

    let streamedToTts = 0;
    let speechStream: CoreSpeechStream | null = null;
    const ensureSpeech = async () => {
      if (speechStream) return speechStream;
      setCoreVoiceTurnState(spaceId, channelId, "speaking");
      this.speaking = true;
      speechStream = await openCoreSpeechStream({ voiceId: core.voice_id });
      this.speech = speechStream;
      const track = speechStream.mediaStreamTrack;
      if (track && this.opts.room) {
        await this.opts.room.localParticipant
          .publishTrack(track, { name: CORE_AUDIO_TRACK_NAME, source: Track.Source.Unknown })
          .catch(() => undefined);
      }
      return speechStream;
    };

    const result = await runCoreToolLoop({
      model: this.opts.model,
      messages,
      tools,
      deps,
      signal,
      onText: (fullText) => {
        const delta = fullText.slice(streamedToTts);
        if (!delta) return;
        streamedToTts = fullText.length;
        void ensureSpeech().then((s) => s.pushText(delta)).catch(() => undefined);
      },
    });

    if (result.pendingChannelCreate) {
      this.pendingChannelCreate = {
        proposal: result.pendingChannelCreate,
        messages: result.messages,
        core,
      };
    }
    if (result.pendingDevicePick) {
      this.pendingDevicePick = {
        pick: result.pendingDevicePick,
        messages: result.messages,
        core,
      };
    }

    const replyText =
      result.text.trim() ||
      (result.tasks.length > 0 ? "On it. I started that for you." : "");

    if (replyText) {
      const s = await ensureSpeech();
      if (streamedToTts === 0) s.pushText(replyText);
      await s.flush();
      const track = s.mediaStreamTrack;
      if (track && this.opts.room) {
        await this.opts.room.localParticipant.unpublishTrack(track).catch(() => undefined);
      }
      s.stop();
      this.speech = null;
      await orchestratorAPI
        .postReply(
          spaceId,
          replyText,
          result.tasks.length ? { tasks: result.tasks } : undefined,
        )
        .catch(() => undefined);
    }
  }

  async maybeSpeakNextReport(): Promise<void> {
    const store = useCoreVoiceStore.getState();
    const next = store.pendingReports[0];
    if (!next) return;
    const present = this.opts.getPresentUserIds();
    if (!shouldSpeakReportInCall(next, this.opts.channelId, present)) {
      // If requester already left the call, drop from voice queue (it remains on the Core page).
      if (!present.has(next.report.requestedBy)) {
        store.shiftReport();
      }
      return;
    }
    const item = store.shiftReport();
    if (!item) return;
    acquireCoreVoiceTurn(this.opts.spaceId, this.opts.channelId);
    setCoreVoiceTurnState(this.opts.spaceId, this.opts.channelId, "speaking");
    this.speaking = true;
    try {
      const core = await orchestratorAPI.get(this.opts.spaceId);
      const stream = await openCoreSpeechStream({ voiceId: core.voice_id });
      this.speech = stream;
      const track = stream.mediaStreamTrack;
      if (track && this.opts.room) {
        await this.opts.room.localParticipant
          .publishTrack(track, { name: CORE_AUDIO_TRACK_NAME, source: Track.Source.Unknown })
          .catch(() => undefined);
      }
      stream.pushText(item.content);
      await stream.flush();
      if (track && this.opts.room) {
        await this.opts.room.localParticipant.unpublishTrack(track).catch(() => undefined);
      }
      stream.stop();
      this.speech = null;
    } finally {
      this.speaking = false;
      releaseCoreVoiceTurn(this.opts.spaceId, this.opts.channelId);
    }
  }

  dispose() {
    this.stopMic();
    this.interruptSpeech();
    this.tokens.dispose();
  }
}
