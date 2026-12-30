import { useCallback, useEffect, useRef, useState } from "react";
import { BackdropIdleOverlay, cn, Surface } from "@misty/ui";
import {
  setBrowserWebviewsSuspended,
  hydrateContentBackdrop,
  useContentBackdrop,
} from "@/features/app-windows";
import type { TabSide } from "@/shell/docking_layout";
import {
  configureBackdropVideo,
  playBackdropVideo,
  readSavedBackdropTime,
  saveBackdropTime,
} from "./backdrop_video";
import { hasWallpaperEffects, useWallpaperEffects } from "./wallpaper_effects";
import { WallpaperEffectsOverlay } from "./WallpaperEffectsOverlay";
import { ScreensaverOffice } from "./ScreensaverOffice";

const backdropMaxStrength = 0.4;
const backdropCurve = 1.5;
function backdropFrameClass(side: TabSide) {
  return cn(
    "mt-[var(--pane-seam-top,0px)] mb-[var(--pane-seam-bottom,0px)]",
    side === "right"
      ? "ml-[var(--pane-seam-left,0px)] mr-[calc(var(--app-rail-width)+var(--hairline))] rounded-tr-[var(--pane-radius,0.75rem)] rounded-tl-[var(--pane-corner-top-left,0px)] rounded-bl-[var(--pane-corner-bottom-left,0px)]"
      : "ml-[calc(var(--app-rail-width)+var(--hairline))] mr-[var(--pane-seam-right,0px)] rounded-tl-[var(--pane-radius,0.75rem)] rounded-tr-[var(--pane-corner-top-right,0px)] rounded-br-[var(--pane-corner-bottom-right,0px)]",
  );
}

export function ContentBackdropLayer({
  side,
  isStartPage = true,
}: {
  side: TabSide;
  isStartPage?: boolean;
}) {
  const url = useContentBackdrop((state) => state.url);
  const kind = useContentBackdrop((state) => state.kind);
  const name = useContentBackdrop((state) => state.name);
  const opacity = useContentBackdrop((state) => state.opacity);
  const idlePauseSeconds = useContentBackdrop((state) => state.idlePauseSeconds);
  const previewNonce = useContentBackdrop((state) => state.previewNonce);
  const lastPreviewNonceRef = useRef(previewNonce);
  const fx = useWallpaperEffects();
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const restoredForUrlRef = useRef<string | null>(null);
  const intentionallyPausedRef = useRef(false);
  const idleTimerRef = useRef<number | null>(null);
  const watchdogTimerRef = useRef<number | null>(null);
  const [idlePaused, setIdlePaused] = useState(false);
  const [videoPlaying, setVideoPlaying] = useState(false);
  const [hasFrozenFrame, setHasFrozenFrame] = useState(false);
  const activeVideo = Boolean(url && kind === "video" && opacity > 0);

  useEffect(() => {
    void hydrateContentBackdrop();
  }, []);

  const freezeFrame = useCallback(() => {
    const video = videoRef.current;
    const canvas = canvasRef.current;
    if (!video || !canvas || video.videoWidth <= 0 || video.videoHeight <= 0) return false;
    if (canvas.width !== video.videoWidth || canvas.height !== video.videoHeight) {
      canvas.width = video.videoWidth;
      canvas.height = video.videoHeight;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return false;
    try {
      ctx.drawImage(video, 0, 0, canvas.width, canvas.height);
      setHasFrozenFrame(true);
      return true;
    } catch {
      return false;
    }
  }, []);

  const clearIdleTimer = useCallback(() => {
    if (idleTimerRef.current !== null) {
      window.clearTimeout(idleTimerRef.current);
      idleTimerRef.current = null;
    }
  }, []);

  const clearWatchdog = useCallback(() => {
    if (watchdogTimerRef.current !== null) {
      window.clearInterval(watchdogTimerRef.current);
      watchdogTimerRef.current = null;
    }
  }, []);

  const enterIdlePause = useCallback(() => {
    clearIdleTimer();
    clearWatchdog();
    const video = videoRef.current;
    if (video) {
      freezeFrame();
      if (video.readyState >= 1) saveBackdropTime(name, video.currentTime);
      intentionallyPausedRef.current = true;
      if (!video.paused) video.pause();
    } else {
      intentionallyPausedRef.current = true;
    }
    setVideoPlaying(false);
    setIdlePaused(true);
  }, [clearIdleTimer, clearWatchdog, freezeFrame, name]);

  const enterIdlePauseRef = useRef(enterIdlePause);
  enterIdlePauseRef.current = enterIdlePause;

  const resumeFromIdle = useCallback(() => {
    clearIdleTimer();
    intentionallyPausedRef.current = false;
    setIdlePaused(false);
    const video = videoRef.current;
    if (!video) return;
    configureBackdropVideo(video);
    if (video.ended) video.currentTime = 0;
    if (video.paused) playBackdropVideo(video, () => enterIdlePauseRef.current());
  }, [clearIdleTimer]);

  useEffect(() => {
    intentionallyPausedRef.current = false;
    clearIdleTimer();
    clearWatchdog();
    setIdlePaused(false);
    setVideoPlaying(false);
    setHasFrozenFrame(false);
  }, [clearIdleTimer, clearWatchdog, kind, url]);

  const attachVideoRef = useCallback((el: HTMLVideoElement | null) => {
    videoRef.current = el;
    if (!el) return;
    configureBackdropVideo(el);
    if (el.paused && !intentionallyPausedRef.current) {
      playBackdropVideo(el, () => enterIdlePauseRef.current());
    }
  }, []);

  useEffect(() => {
    if (!activeVideo || idlePaused) {
      clearWatchdog();
      return;
    }

    let lastTime = -1;
    let stuckTicks = 0;

    const watchdog = () => {
      if (intentionallyPausedRef.current) return;
      const video = videoRef.current;
      if (!video) return;
      if (video.paused || video.ended) {
        stuckTicks = 0;
        configureBackdropVideo(video);
        if (video.ended) video.currentTime = 0;
        playBackdropVideo(video, () => enterIdlePauseRef.current());
        return;
      }
      if (video.readyState >= 2) {
        if (video.currentTime === lastTime) {
          stuckTicks += 1;
          if (stuckTicks >= 2) {
            stuckTicks = 0;
            const duration = video.duration;
            video.currentTime =
              Number.isFinite(duration) && duration > 0 && video.currentTime + 0.05 < duration
                ? video.currentTime + 0.05
                : 0;
            playBackdropVideo(video, () => enterIdlePauseRef.current());
          }
        } else {
          lastTime = video.currentTime;
          stuckTicks = 0;
        }
      }
    };

    watchdogTimerRef.current = window.setInterval(watchdog, 5_000);
    return clearWatchdog;
  }, [activeVideo, clearWatchdog, idlePaused]);

  useEffect(() => {
    if (idlePauseSeconds === 0 && intentionallyPausedRef.current) {
      resumeFromIdle();
    }

    const ensurePlaying = () => {
      if (!activeVideo || intentionallyPausedRef.current) return;
      const video = videoRef.current;
      if (!video) return;
      configureBackdropVideo(video);
      if (video.ended) video.currentTime = 0;
      if (video.paused) playBackdropVideo(video, () => enterIdlePauseRef.current());
    };

    const persistPosition = () => {
      if (!activeVideo) return;
      const video = videoRef.current;
      if (video && video.readyState >= 1) saveBackdropTime(name, video.currentTime);
    };

    const scheduleIdlePause = () => {
      clearIdleTimer();
      if (idlePauseSeconds <= 0 || intentionallyPausedRef.current) {
        return;
      }
      idleTimerRef.current = window.setTimeout(() => {
        idleTimerRef.current = null;
        enterIdlePause();
      }, idlePauseSeconds * 1_000);
    };

    let lastActivityReset = 0;
    const resetActivity = () => {
      if (intentionallyPausedRef.current) return;
      const now = Date.now();
      if (now - lastActivityReset < 1_000) return;
      lastActivityReset = now;
      scheduleIdlePause();
      ensurePlaying();
    };

    const onVisibilityChange = () => {
      if (document.hidden) {
        scheduleIdlePause();
      } else if (!intentionallyPausedRef.current) {
        scheduleIdlePause();
        ensurePlaying();
      }
    };

    const onBlur = () => {
      scheduleIdlePause();
    };

    const onFocusOrShow = () => {
      if (intentionallyPausedRef.current) return;
      scheduleIdlePause();
      ensurePlaying();
    };

    const onPointerDown = () => {
      if (intentionallyPausedRef.current) return;
      lastActivityReset = Date.now();
      scheduleIdlePause();
      ensurePlaying();
    };

    const onKeyDown = (event: KeyboardEvent) => {
      if (intentionallyPausedRef.current) {
        event.preventDefault();
        event.stopPropagation();
        resumeFromIdle();
        return;
      }
      lastActivityReset = Date.now();
      scheduleIdlePause();
      ensurePlaying();
    };

    if (!intentionallyPausedRef.current) {
      ensurePlaying();
      scheduleIdlePause();
    }

    document.addEventListener("visibilitychange", onVisibilityChange);
    window.addEventListener("blur", onBlur);
    window.addEventListener("focus", onFocusOrShow);
    window.addEventListener("pageshow", onFocusOrShow);
    window.addEventListener("pagehide", persistPosition);
    window.addEventListener("beforeunload", persistPosition);
    window.addEventListener("pointermove", resetActivity, { passive: true });
    window.addEventListener("wheel", resetActivity, { passive: true });
    window.addEventListener("pointerdown", onPointerDown, { capture: true });
    window.addEventListener("keydown", onKeyDown, { capture: true });
    return () => {
      persistPosition();
      clearIdleTimer();
      document.removeEventListener("visibilitychange", onVisibilityChange);
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("focus", onFocusOrShow);
      window.removeEventListener("pageshow", onFocusOrShow);
      window.removeEventListener("pagehide", persistPosition);
      window.removeEventListener("beforeunload", persistPosition);
      window.removeEventListener("pointermove", resetActivity);
      window.removeEventListener("wheel", resetActivity);
      window.removeEventListener("pointerdown", onPointerDown, { capture: true });
      window.removeEventListener("keydown", onKeyDown, { capture: true });
    };
  }, [activeVideo, clearIdleTimer, enterIdlePause, idlePauseSeconds, name, resumeFromIdle, url]);

  useEffect(() => {
    if (previewNonce === lastPreviewNonceRef.current) return;
    lastPreviewNonceRef.current = previewNonce;
    enterIdlePause();
  }, [enterIdlePause, previewNonce]);

  useEffect(() => {
    setBrowserWebviewsSuspended(idlePaused, "backdrop-screensaver");
    return () => setBrowserWebviewsSuspended(false, "backdrop-screensaver");
  }, [idlePaused]);

  const hasBackdrop = Boolean(url && kind && opacity > 0);
  const hasFx = hasWallpaperEffects(fx);
  const suppressedByScope = fx.startPageOnly && !isStartPage;
  const showLayer = !suppressedByScope && (hasBackdrop || hasFx);
  const strength = backdropMaxStrength * opacity ** backdropCurve;
  const frameClass = backdropFrameClass(side);

  return (
    <>
      {showLayer ? (
        <div
          aria-hidden="true"
          data-content-backdrop=""
          style={{ gridColumn: "var(--shell-frame-columns, 1 / -1)", gridRow: 3 }}
          className={cn("pointer-events-none relative z-0 overflow-hidden", frameClass)}
        >
          {hasBackdrop && url ? (
            <>
              {kind === "video" ? (
                <>
                  <video
                    ref={attachVideoRef}
                    key={url}
                    src={url}
                    autoPlay
                    loop
                    muted
                    playsInline
                    controls={false}
                    disablePictureInPicture
                    disableRemotePlayback
                    preload="auto"
                    onLoadedMetadata={(event) => {
                      const el = event.currentTarget;
                      configureBackdropVideo(el);
                      if (restoredForUrlRef.current !== url) {
                        restoredForUrlRef.current = url;
                        const saved = readSavedBackdropTime(name);
                        if (saved > 0 && Number.isFinite(el.duration) && saved < el.duration) {
                          el.currentTime = saved;
                        }
                      }
                      if (!intentionallyPausedRef.current) {
                        playBackdropVideo(el, () => enterIdlePauseRef.current());
                      }
                    }}
                    onLoadedData={(event) => {
                      const el = event.currentTarget;
                      configureBackdropVideo(el);
                      freezeFrame();
                      if (!intentionallyPausedRef.current) {
                        playBackdropVideo(el, () => enterIdlePauseRef.current());
                      }
                    }}
                    onCanPlay={(event) => {
                      const el = event.currentTarget;
                      configureBackdropVideo(el);
                      if (!hasFrozenFrame) freezeFrame();
                      if (el.paused && !intentionallyPausedRef.current) {
                        playBackdropVideo(el, () => enterIdlePauseRef.current());
                      }
                    }}
                    onCanPlayThrough={(event) => {
                      const el = event.currentTarget;
                      configureBackdropVideo(el);
                      if (el.paused && !intentionallyPausedRef.current) {
                        playBackdropVideo(el, () => enterIdlePauseRef.current());
                      }
                    }}
                    onPlaying={() => {
                      if (!intentionallyPausedRef.current) setVideoPlaying(true);
                    }}
                    onPause={(event) => {
                      setVideoPlaying(false);
                      if (intentionallyPausedRef.current) return;
                      const el = event.currentTarget;
                      freezeFrame();
                      configureBackdropVideo(el);
                      playBackdropVideo(el, () => enterIdlePauseRef.current());
                    }}
                    onStalled={(event) => {
                      if (intentionallyPausedRef.current) return;
                      const el = event.currentTarget;
                      configureBackdropVideo(el);
                      if (el.paused) playBackdropVideo(el, () => enterIdlePauseRef.current());
                    }}
                    onEnded={(event) => {
                      if (intentionallyPausedRef.current) return;
                      const el = event.currentTarget;
                      el.currentTime = 0;
                      playBackdropVideo(el, () => enterIdlePauseRef.current());
                    }}
                    style={{ opacity: videoPlaying && !idlePaused ? 1 : 0 }}
                    className="h-full w-full rounded-[inherit] object-cover"
                  />
                  <canvas
                    ref={canvasRef}
                    aria-hidden="true"
                    style={{ opacity: hasFrozenFrame && (!videoPlaying || idlePaused) ? 1 : 0 }}
                    className="pointer-events-none absolute inset-0 h-full w-full rounded-[inherit] object-cover"
                  />
                </>
              ) : (
                <img src={url} alt="" className="h-full w-full rounded-[inherit] object-cover" />
              )}
              <Surface
                tone="workspace"
                aria-hidden="true"
                className="pointer-events-none absolute inset-0 rounded-[inherit]"
                style={{ opacity: 1 - strength }}
              />
            </>
          ) : null}
          <WallpaperEffectsOverlay fx={fx} />
        </div>
      ) : null}
      <BackdropIdleOverlay open={idlePaused} onResume={resumeFromIdle}>
        {idlePaused ? <ScreensaverOffice /> : null}
      </BackdropIdleOverlay>
    </>
  );
}
