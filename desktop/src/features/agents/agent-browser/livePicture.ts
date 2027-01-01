import { Channel, invoke } from "@tauri-apps/api/core";

/** `private` while the page asks for a sign-in or the person has it. */
export type LivePictureState = "waiting" | "live" | "private";

const AGAIN_MS = 1_000;
const MOST_TRIES = 8;
const RESIZED_MS = 200;

/**
 * Draws a page on a canvas as it changes. The browser sends the next picture only after this one is drawn, so a busy
 * window skips pictures instead of falling behind. It rests while the window is hidden.
 */
export function watchLivePicture({
  canvas,
  viewId,
  runId,
  onState,
}: {
  canvas: HTMLCanvasElement;
  viewId: string;
  runId?: string;
  onState: (state: LivePictureState) => void;
}): () => void {
  let stopped = false;
  let stream: string | undefined;
  let started: Promise<unknown> = Promise.resolve();
  let drawing: Promise<void> = Promise.resolve();
  let again: ReturnType<typeof setTimeout> | undefined;
  let resized: ReturnType<typeof setTimeout> | undefined;
  let tries = 0;
  let told = "";

  const size = () => {
    const shown = {
      width: canvas.clientWidth * window.devicePixelRatio,
      height: canvas.clientHeight * window.devicePixelRatio,
    };
    told = `${shown.width}x${shown.height}`;
    return shown;
  };
  const seen = (streamId: string) =>
    void invoke("browser_live_picture_seen", { streamId, ...size() }).catch(() => undefined);

  const draw = async (streamId: string, jpeg: ArrayBuffer) => {
    if (stream !== streamId) return;
    try {
      const picture = await createImageBitmap(new Blob([jpeg], { type: "image/jpeg" }));
      if (stream === streamId) {
        if (canvas.width !== picture.width) canvas.width = picture.width;
        if (canvas.height !== picture.height) canvas.height = picture.height;
        canvas.getContext("2d")?.drawImage(picture, 0, 0);
        tries = 0;
        onState("live");
      }
      picture.close();
    } catch {
      // A picture that can't be read is skipped.
    }
    if (stream === streamId) seen(streamId);
  };

  const clear = () => canvas.getContext("2d")?.clearRect(0, 0, canvas.width, canvas.height);

  const start = () => {
    if (stopped || stream || document.hidden) return;
    const streamId = crypto.randomUUID();
    stream = streamId;
    const frames = new Channel<ArrayBuffer>();
    const notes = new Channel<"private" | "ended">();
    const lost = () => {
      if (stream !== streamId) return;
      stream = undefined;
      onState("waiting");
      // The page may only be waking up.
      if (!stopped && ++tries <= MOST_TRIES) again = setTimeout(start, AGAIN_MS);
    };
    frames.onmessage = (jpeg) => {
      drawing = drawing.then(() => draw(streamId, jpeg));
    };
    notes.onmessage = (note) => {
      if (stream !== streamId) return;
      if (note === "ended") return lost();
      // After a picture that is still being drawn.
      drawing = drawing.then(() => {
        if (stream !== streamId) return;
        clear();
        onState("private");
      });
    };
    started = invoke("browser_live_picture_start", {
      request: { id: viewId, streamId, runId: runId ?? null, ...size() },
      frames,
      notes,
    });
    started.catch(lost);
  };

  const end = () => {
    clearTimeout(again);
    const streamId = stream;
    if (!streamId) return;
    stream = undefined;
    void started
      .then(() => invoke("browser_live_picture_stop", { streamId }))
      .catch(() => undefined);
  };

  const visibility = () => {
    if (document.hidden) return end();
    tries = 0;
    start();
  };
  document.addEventListener("visibilitychange", visibility);
  const sizes = new ResizeObserver(() => {
    clearTimeout(resized);
    resized = setTimeout(() => {
      const before = told;
      size();
      if (stream && told !== before) seen(stream);
    }, RESIZED_MS);
  });
  sizes.observe(canvas);
  start();

  return () => {
    stopped = true;
    document.removeEventListener("visibilitychange", visibility);
    sizes.disconnect();
    clearTimeout(resized);
    end();
  };
}
