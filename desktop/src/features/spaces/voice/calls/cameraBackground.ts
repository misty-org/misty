import type { ProcessorOptions, Track, TrackProcessor } from "livekit-client";
import type { CameraBackgroundPref } from "./callDevices";

/**
 * Pure on-device Canvas background processor for LiveKit local camera tracks.
 * Supports soft radial/edge background blur and virtual backdrop replacement (solid studio dark,
 * warm gradient, or custom image) without sending frames to any external service.
 */
export function createCameraBackgroundProcessor(
  getPref: () => CameraBackgroundPref,
): TrackProcessor<Track.Kind.Video, ProcessorOptions<Track.Kind.Video>> {
  let canvas: HTMLCanvasElement | null = null;
  let ctx: CanvasRenderingContext2D | null = null;
  let maskCanvas: HTMLCanvasElement | null = null;
  let maskCtx: CanvasRenderingContext2D | null = null;
  let video: HTMLVideoElement | null = null;
  let rafId = 0;
  let running = false;
  let bgImage: HTMLImageElement | null = null;
  let bgImageSrc = "";
  let processedTrack: MediaStreamTrack | undefined;

  const ensureBgImage = (src: string | undefined) => {
    if (!src) {
      bgImage = null;
      bgImageSrc = "";
      return;
    }
    if (src === bgImageSrc) return;
    bgImageSrc = src;
    const img = new Image();
    img.src = src;
    bgImage = img;
  };

  const renderFrame = () => {
    if (!running || !video || !canvas || !ctx || !maskCanvas || !maskCtx) return;
    if (video.readyState >= 2 && video.videoWidth > 0 && video.videoHeight > 0) {
      if (canvas.width !== video.videoWidth || canvas.height !== video.videoHeight) {
        canvas.width = video.videoWidth;
        canvas.height = video.videoHeight;
        maskCanvas.width = video.videoWidth;
        maskCanvas.height = video.videoHeight;
      }
      const w = canvas.width;
      const h = canvas.height;
      const pref = getPref();

      if (pref.mode === "none") {
        ctx.filter = "none";
        ctx.drawImage(video, 0, 0, w, h);
      } else {
        // 1. Draw chosen background layer
        if (pref.mode === "blur") {
          ctx.save();
          ctx.filter = "blur(14px)";
          ctx.drawImage(video, -16, -16, w + 32, h + 32);
          ctx.restore();
        } else if (pref.mode === "studio") {
          const grad = ctx.createRadialGradient(
            w * 0.5,
            h * 0.35,
            w * 0.08,
            w * 0.5,
            h * 0.5,
            w * 0.8,
          );
          grad.addColorStop(0, "#2f3342");
          grad.addColorStop(1, "#14161d");
          ctx.fillStyle = grad;
          ctx.fillRect(0, 0, w, h);
        } else if (pref.mode === "warm") {
          const grad = ctx.createLinearGradient(0, 0, w, h);
          grad.addColorStop(0, "#3b2c35");
          grad.addColorStop(0.5, "#262333");
          grad.addColorStop(1, "#1c2430");
          ctx.fillStyle = grad;
          ctx.fillRect(0, 0, w, h);
        } else if (pref.mode === "image") {
          ensureBgImage(pref.imageDataUrl);
          if (bgImage && bgImage.complete && bgImage.naturalWidth > 0) {
            ctx.drawImage(bgImage, 0, 0, w, h);
          } else {
            ctx.fillStyle = "#1c1e26";
            ctx.fillRect(0, 0, w, h);
          }
        }

        // 2. Soft feathered portrait vignette matte preserving the foreground speaker in frame center
        maskCtx.clearRect(0, 0, w, h);
        maskCtx.globalCompositeOperation = "source-over";
        maskCtx.drawImage(video, 0, 0, w, h);
        maskCtx.globalCompositeOperation = "destination-in";
        const matte = maskCtx.createRadialGradient(
          w * 0.5,
          h * 0.56,
          Math.min(w, h) * 0.24,
          w * 0.5,
          h * 0.56,
          Math.min(w, h) * 0.56,
        );
        matte.addColorStop(0, "rgba(0,0,0,1)");
        matte.addColorStop(0.65, "rgba(0,0,0,0.94)");
        matte.addColorStop(1, "rgba(0,0,0,0)");
        maskCtx.fillStyle = matte;
        maskCtx.fillRect(0, 0, w, h);
        maskCtx.globalCompositeOperation = "source-over";

        ctx.drawImage(maskCanvas, 0, 0, w, h);
      }
    }
    rafId = window.requestAnimationFrame(renderFrame);
  };

  const processor: TrackProcessor<Track.Kind.Video, ProcessorOptions<Track.Kind.Video>> = {
    name: "misty-camera-background",
    async init(opts) {
      video = document.createElement("video");
      video.muted = true;
      video.playsInline = true;
      video.srcObject = new MediaStream([opts.track]);
      await video.play().catch(() => undefined);

      canvas = document.createElement("canvas");
      canvas.width = opts.track.getSettings().width || 640;
      canvas.height = opts.track.getSettings().height || 360;
      ctx = canvas.getContext("2d");

      maskCanvas = document.createElement("canvas");
      maskCanvas.width = canvas.width;
      maskCanvas.height = canvas.height;
      maskCtx = maskCanvas.getContext("2d");

      running = true;
      renderFrame();

      const stream = canvas.captureStream(30);
      processedTrack = stream.getVideoTracks()[0];
      processor.processedTrack = processedTrack;
    },
    async restart(opts) {
      await processor.destroy();
      await processor.init(opts);
    },
    async destroy() {
      running = false;
      if (rafId) window.cancelAnimationFrame(rafId);
      rafId = 0;
      processedTrack?.stop();
      processedTrack = undefined;
      processor.processedTrack = undefined;
      if (video) {
        video.pause();
        video.srcObject = null;
        video = null;
      }
      canvas = null;
      ctx = null;
      maskCanvas = null;
      maskCtx = null;
    },
  };
  return processor;
}
