const FRAME_MS = 20;
/** Kept from before speech is noticed, so its first word isn't cut off. */
const BEFORE_FRAMES = 25;
const STARTS_AFTER_MS = 100;
/** While the agent talks, what is left of its voice must not pass for the person's. */
const STARTS_AFTER_GUARDED_MS = 240;
/** Long enough to think between two words. */
const ENDS_AFTER_MS = 800;
const MOST_MS = 30_000;
const LEAST_LEVEL = 250;
const MOST_FLOOR = 400;

function level(frame: Int16Array): number {
  let sum = 0;
  for (const sample of frame) sum += sample * sample;
  return Math.sqrt(sum / Math.max(1, frame.length));
}

function join(frames: readonly Int16Array[]): Int16Array {
  const all = new Int16Array(frames.reduce((total, frame) => total + frame.length, 0));
  let at = 0;
  for (const frame of frames) {
    all.set(frame, at);
    at += frame.length;
  }
  return all;
}

export type Heard = { type: "start" } | { type: "end"; samples: Int16Array };

/** Tells when someone starts and stops talking, from 20 ms frames, against the room's own noise. */
export class SpeechDetector {
  private floor = 80;
  private before: Int16Array[] = [];
  private taken: Int16Array[] = [];
  private loudMs = 0;
  private quietMs = 0;
  private quietest = Infinity;
  private speaking = false;

  /** `guarded` while the agent's own voice is playing. */
  push(frame: Int16Array, guarded: boolean): Heard | undefined {
    const now = level(frame);
    const needed = Math.max(LEAST_LEVEL, this.floor * 3);
    if (this.speaking) {
      this.taken.push(frame);
      this.quietest = Math.min(this.quietest, now);
      this.quietMs = now >= needed ? 0 : this.quietMs + FRAME_MS;
      const tooLong = this.taken.length * FRAME_MS >= MOST_MS;
      if (this.quietMs < ENDS_AFTER_MS && !tooLong) return undefined;
      // Sound that never stopped is the room's: it counts as silence from now on.
      if (tooLong) this.floor = Math.min(MOST_FLOOR, Math.max(this.floor, this.quietest));
      const samples = join(this.taken);
      this.reset();
      return { type: "end", samples };
    }

    this.before.push(frame);
    if (this.before.length > BEFORE_FRAMES) this.before.shift();
    if (now >= (guarded ? needed * 2 : needed)) {
      this.loudMs += FRAME_MS;
      this.quietMs = 0;
    } else {
      const speed = now < this.floor ? 0.2 : 0.02;
      if (!guarded) this.floor = Math.min(MOST_FLOOR, this.floor + (now - this.floor) * speed);
      this.quietMs += FRAME_MS;
      if (this.quietMs >= 120) this.loudMs = 0;
    }
    if (this.loudMs < (guarded ? STARTS_AFTER_GUARDED_MS : STARTS_AFTER_MS)) return undefined;
    this.speaking = true;
    this.taken = this.before;
    this.before = [];
    this.quietMs = 0;
    this.quietest = Infinity;
    return { type: "start" };
  }

  reset() {
    this.before = [];
    this.taken = [];
    this.loudMs = 0;
    this.quietMs = 0;
    this.speaking = false;
  }
}
