import { invoke } from "@api/native/invoke";
import { sentencesOf } from "./callWords";

/**
 * The agent's voice in a call. The computer's own voice makes each sentence and the page plays it,
 * so the microphone's echo cancellation knows it and the person can talk over it.
 */
export class CallVoice {
  private readonly context = new AudioContext();
  private line: Promise<void> = Promise.resolve();
  private turn = 0;
  private waiting = 0;
  private held = false;
  private playing?: { source: AudioBufferSourceNode; finish(): void };

  constructor(
    private readonly options: {
      speaker: string;
      voice(): string;
      onChange(speaking: boolean): void;
      onError(message: string): void;
    },
  ) {
    const context = this.context as AudioContext & { setSinkId?(id: string): Promise<void> };
    if (options.speaker) void context.setSinkId?.(options.speaker).catch(() => undefined);
    void context.resume().catch(() => undefined);
  }

  /** Whether it can be heard right now. */
  get audible() {
    return Boolean(this.playing) && !this.held;
  }

  say(text: string) {
    const turn = this.turn;
    for (const sentence of sentencesOf(text)) {
      const sound = this.record(sentence);
      sound.catch(() => undefined);
      this.waiting += 1;
      this.options.onChange(true);
      this.line = this.line.then(async () => {
        try {
          if (turn !== this.turn) return;
          const buffer = await sound;
          if (turn === this.turn) await this.play(buffer);
        } catch (error) {
          if (turn !== this.turn) return;
          this.turn += 1;
          this.options.onError(typeof error === "string" ? error : "The agent couldn’t be heard.");
        } finally {
          this.waiting -= 1;
          if (!this.waiting) this.options.onChange(false);
        }
      });
    }
  }

  /** Goes quiet at once, and can go on where it was if nobody was really talking. */
  hold() {
    this.held = true;
    void this.context.suspend().catch(() => undefined);
  }

  goOn() {
    if (!this.held) return;
    this.held = false;
    void this.context.resume().catch(() => undefined);
  }

  /** Drops everything it was going to say. */
  stop() {
    this.turn += 1;
    this.playing?.source.disconnect();
    this.playing?.finish();
    this.goOn();
  }

  close() {
    this.stop();
    void this.context.close().catch(() => undefined);
  }

  private async record(text: string): Promise<AudioBuffer> {
    const wav = await invoke<ArrayBuffer>("voice_call_speech", {
      text,
      voice: this.options.voice() || null,
    });
    return this.context.decodeAudioData(wav);
  }

  private play(buffer: AudioBuffer): Promise<void> {
    return new Promise((resolve) => {
      const source = this.context.createBufferSource();
      const finish = () => {
        if (this.playing?.source === source) this.playing = undefined;
        resolve();
      };
      source.buffer = buffer;
      source.onended = finish;
      source.connect(this.context.destination);
      this.playing = { source, finish };
      source.start();
    });
  }
}
