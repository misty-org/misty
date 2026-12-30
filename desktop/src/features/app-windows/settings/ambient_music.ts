export type AmbientTrackId = "off" | "lofi_pad" | "soft_rain" | "deep_ocean" | "focus_hum";

export interface AmbientMusicState {
  track: AmbientTrackId;
  volume: number; // 0..100
  playing: boolean;
}

const MUSIC_PREF_KEY = "misty.audio.ambientMusic.v1";

export const AMBIENT_TRACKS: ReadonlyArray<{
  id: AmbientTrackId;
  label: string;
  description: string;
}> = [
  { id: "off", label: "Off", description: "Silent" },
  { id: "lofi_pad", label: "Warm Lo-Fi Pad", description: "Soft detuned synth chord drone" },
  { id: "soft_rain", label: "Soft Rain", description: "Filtered ambient rainfall" },
  { id: "deep_ocean", label: "Deep Ocean", description: "Slow rolling coastal waves" },
  { id: "focus_hum", label: "Focus Hum", description: "Gentle harmonic studio bed" },
];

export function readAmbientMusicPrefs(): { track: AmbientTrackId; volume: number } {
  try {
    const raw = window.localStorage.getItem(MUSIC_PREF_KEY);
    const parsed = raw
      ? (JSON.parse(raw) as Partial<{ track: AmbientTrackId; volume: number }>)
      : {};
    const track = AMBIENT_TRACKS.some((t) => t.id === parsed.track) ? parsed.track! : "off";
    const volume =
      typeof parsed.volume === "number" ? Math.min(100, Math.max(0, parsed.volume)) : 30;
    return { track, volume };
  } catch {
    return { track: "off", volume: 30 };
  }
}

function savePrefs(track: AmbientTrackId, volume: number) {
  try {
    window.localStorage.setItem(MUSIC_PREF_KEY, JSON.stringify({ track, volume }));
  } catch {}
}

class AmbientEngine {
  private ctx: AudioContext | null = null;
  private master: GainNode | null = null;
  private stopNodes: Array<() => void> = [];
  private state: AmbientMusicState;
  private listeners = new Set<(state: AmbientMusicState) => void>();

  constructor() {
    const saved = readAmbientMusicPrefs();
    this.state = { track: saved.track, volume: saved.volume, playing: false };
  }

  getState(): AmbientMusicState {
    return this.state;
  }

  subscribe(fn: (state: AmbientMusicState) => void): () => void {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  private emit() {
    for (const fn of this.listeners) fn(this.state);
  }

  private teardownNodes() {
    for (const stop of this.stopNodes) {
      try {
        stop();
      } catch {}
    }
    this.stopNodes = [];
  }

  private ensureContext(): AudioContext | null {
    const Ctor =
      window.AudioContext ??
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!Ctor) return null;
    if (!this.ctx) {
      this.ctx = new Ctor();
      this.master = this.ctx.createGain();
      this.master.gain.value = (this.state.volume / 100) * 0.25;
      this.master.connect(this.ctx.destination);
    }
    if (this.ctx.state === "suspended") void this.ctx.resume();
    return this.ctx;
  }

  private buildNoiseBuffer(ctx: AudioContext, brown: boolean): AudioBuffer {
    const length = ctx.sampleRate * 3;
    const buffer = ctx.createBuffer(1, length, ctx.sampleRate);
    const data = buffer.getChannelData(0);
    let last = 0;
    for (let i = 0; i < length; i += 1) {
      const white = Math.random() * 2 - 1;
      if (brown) {
        last = (last + 0.02 * white) / 1.02;
        data[i] = last * 3.2;
      } else {
        last = 0.92 * last + 0.08 * white;
        data[i] = last * 2.1;
      }
    }
    return buffer;
  }

  play(track: AmbientTrackId) {
    this.teardownNodes();
    savePrefs(track, this.state.volume);
    if (track === "off") {
      this.state = { ...this.state, track: "off", playing: false };
      this.emit();
      return;
    }
    const ctx = this.ensureContext();
    if (!ctx || !this.master) {
      this.state = { ...this.state, track, playing: false };
      this.emit();
      return;
    }
    this.master.gain.setTargetAtTime((this.state.volume / 100) * 0.25, ctx.currentTime, 0.15);

    if (track === "soft_rain" || track === "deep_ocean") {
      const src = ctx.createBufferSource();
      src.buffer = this.buildNoiseBuffer(ctx, track === "deep_ocean");
      src.loop = true;
      const filter = ctx.createBiquadFilter();
      filter.type = track === "soft_rain" ? "bandpass" : "lowpass";
      filter.frequency.value = track === "soft_rain" ? 1100 : 280;
      const lfo = ctx.createOscillator();
      const lfoGain = ctx.createGain();
      lfo.frequency.value = track === "deep_ocean" ? 0.12 : 0.25;
      lfoGain.gain.value = track === "deep_ocean" ? 120 : 220;
      lfo.connect(lfoGain).connect(filter.frequency);
      src.connect(filter).connect(this.master);
      src.start();
      lfo.start();
      this.stopNodes.push(() => {
        src.stop();
        lfo.stop();
        src.disconnect();
        filter.disconnect();
      });
    } else {
      const freqs = track === "lofi_pad" ? [174.61, 220, 261.63, 329.63] : [216, 324, 432];
      const filter = ctx.createBiquadFilter();
      filter.type = "lowpass";
      filter.frequency.value = track === "lofi_pad" ? 620 : 480;
      filter.connect(this.master);
      for (const f of freqs) {
        const osc = ctx.createOscillator();
        osc.type = track === "lofi_pad" ? "triangle" : "sine";
        osc.frequency.value = f;
        osc.detune.value = (Math.random() - 0.5) * 6;
        const g = ctx.createGain();
        g.gain.value = 0.22 / freqs.length;
        osc.connect(g).connect(filter);
        osc.start();
        this.stopNodes.push(() => {
          osc.stop();
          osc.disconnect();
        });
      }
      this.stopNodes.push(() => filter.disconnect());
    }

    this.state = { ...this.state, track, playing: true };
    this.emit();
  }

  stop() {
    this.teardownNodes();
    this.state = { ...this.state, playing: false };
    this.emit();
  }

  toggle() {
    if (this.state.playing) {
      this.stop();
    } else {
      const target = this.state.track === "off" ? "lofi_pad" : this.state.track;
      this.play(target);
    }
  }

  setVolume(volume: number) {
    const clamped = Math.min(100, Math.max(0, Math.round(volume)));
    savePrefs(this.state.track, clamped);
    this.state = { ...this.state, volume: clamped };
    if (this.ctx && this.master) {
      this.master.gain.setTargetAtTime((clamped / 100) * 0.25, this.ctx.currentTime, 0.08);
    }
    this.emit();
  }
}

export const ambientMusic = new AmbientEngine();
