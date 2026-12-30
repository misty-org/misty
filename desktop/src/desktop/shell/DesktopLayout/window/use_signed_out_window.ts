import { desktopOs } from "@/shared/platform/desktop_os";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { LogicalSize, type PhysicalPosition, type PhysicalSize } from "@tauri-apps/api/dpi";
import { getAllWindows, getCurrentWindow, type Window } from "@tauri-apps/api/window";
import { useEffect } from "react";

const SIGNED_OUT_WINDOW_SIZE = { width: 760, height: 640 };
/** What a new window opens at, the same as in tauri.conf.json. */
const NEW_WINDOW_SIZE = { width: 1280, height: 820 };

let locked = false;

export function isSignedOutWindowLocked(): boolean {
  return locked;
}

/** Without a size, the window had only ever been the sign-in size, so it opens like a new one. */
type WindowPlacement = {
  size: PhysicalSize | null;
  position: PhysicalPosition;
  maximized: boolean;
};

export function useSignedOutWindow(signedOut: boolean) {
  useEffect(() => {
    if (!signedOut || !hasTauriInternals()) return;
    const window = getCurrentWindow();
    locked = true;
    const shrink = (async (): Promise<WindowPlacement> => {
      if (await window.isFullscreen()) await window.setFullscreen(false);
      const maximized = await window.isMaximized();
      if (maximized) await window.unmaximize();
      const size = await window.innerSize();
      const width = Math.round(size.width / (await window.scaleFactor()));
      const placement = {
        size: width === SIGNED_OUT_WINDOW_SIZE.width ? null : size,
        position: await window.outerPosition(),
        maximized,
      };
      await window.setSize(
        new LogicalSize(SIGNED_OUT_WINDOW_SIZE.width, SIGNED_OUT_WINDOW_SIZE.height),
      );
      await window.center();
      // GTK ignores new sizes for a window that can't be resized, and this one still fits its page.
      if (desktopOs() !== "linux") {
        await window.setResizable(false);
        await window.setMaximizable(false);
      }
      return placement;
    })();
    const stopFitting = fitToSignedOutPage(window, shrink);
    return () => {
      locked = false;
      stopFitting();
      void shrink
        .then(async (placement) => {
          await window.setResizable(true);
          await window.setMaximizable(true);
          if (placement.size) {
            await window.setSize(placement.size);
            await window.setPosition(placement.position);
          } else {
            const { availWidth, availHeight } = globalThis.screen;
            await window.setSize(
              new LogicalSize(
                Math.min(NEW_WINDOW_SIZE.width, availWidth || NEW_WINDOW_SIZE.width),
                Math.min(NEW_WINDOW_SIZE.height, availHeight || NEW_WINDOW_SIZE.height),
              ),
            );
            await window.center();
          }
          if (placement.maximized) await window.maximize();
        })
        .catch(() => undefined);
    };
  }, [signedOut]);
}

function fitToSignedOutPage(window: Window, ready: Promise<unknown>): () => void {
  let stopped = false;
  let applied = 0;
  let frame = 0;
  const sizeObserver = new ResizeObserver(() => schedule());
  let observed: Element | null = null;

  const fit = () => {
    frame = 0;
    if (stopped) return;
    const page = document.querySelector<HTMLElement>('[data-slot="step-page"]');
    const content = page?.querySelector<HTMLElement>('[data-slot="step-page-content"]') ?? null;
    if (content !== observed) {
      if (observed) sizeObserver.unobserve(observed);
      if (content) sizeObserver.observe(content);
      observed = content;
    }
    let height = SIGNED_OUT_WINDOW_SIZE.height;
    if (page && content) {
      const style = getComputedStyle(page);
      const padding = parseFloat(style.paddingTop) + parseFloat(style.paddingBottom);
      const outside = globalThis.innerHeight - page.clientHeight;
      height = Math.max(height, Math.ceil(outside + padding + content.offsetHeight));
    }
    height = Math.min(height, globalThis.screen.availHeight);
    if (height === applied) return;
    applied = height;
    void window
      .setSize(new LogicalSize(SIGNED_OUT_WINDOW_SIZE.width, height))
      .then(() => window.center())
      .catch(() => undefined);
  };
  const schedule = () => {
    if (!frame && !stopped) frame = requestAnimationFrame(fit);
  };
  const pageObserver = new MutationObserver(schedule);
  void ready.then(() => {
    if (stopped) return;
    applied = SIGNED_OUT_WINDOW_SIZE.height;
    pageObserver.observe(document.body, { childList: true, subtree: true });
    schedule();
  });
  return () => {
    stopped = true;
    cancelAnimationFrame(frame);
    pageObserver.disconnect();
    sizeObserver.disconnect();
  };
}

const isAppWindow = (label: string) => label.startsWith("window-");

export function useOtherWindowsHiddenWhileAddingAccount(addingAccount: boolean) {
  useEffect(() => {
    if (!addingAccount || !hasTauriInternals()) return;
    const current = getCurrentWindow().label;
    const hidden = (async (): Promise<Window[]> => {
      const others: Window[] = [];
      for (const window of await getAllWindows()) {
        if (window.label === current || !isAppWindow(window.label)) continue;
        if (!(await window.isVisible().catch(() => false))) continue;
        await window.hide().catch(() => undefined);
        others.push(window);
      }
      return others;
    })();
    return () => {
      void hidden
        .then((others) => Promise.all(others.map((window) => window.show().catch(() => undefined))))
        .then(() => getCurrentWindow().setFocus())
        .catch(() => undefined);
    };
  }, [addingAccount]);
}
