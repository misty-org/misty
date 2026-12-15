import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { sidebarWidthMin, useSidebarWidthStore } from "@/shell/sidebar_width";
import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  enableModernWindowStyle,
  trafficLightOffsetDefault,
  trafficLightRestY,
} from "@/native/runtime";
import {
  setBrowserPointerTrackingEnabled,
  setBrowserWebviewsSuspended,
} from "@/features/app-windows";
import { cn, Surface } from "@misty/ui";
import { designPx, uiPx } from "@misty/ui";

const lightsDrop = () => uiPx(sidebarHeadCenter) - trafficLightRestY;
const lightsInset = 2;
const sidebarHeadCenter = 25.5;

const edgeZone = 8;
const hideDelayMs = 180;
const sidebarCloseDistance = 70;
const slide = { duration: 260, easing: "cubic-bezier(0.22, 1, 0.36, 1)" };

export function SidebarDrawer(props: {
  side: "left" | "right";
  gridColumn: number;
  rail?: ReactNode;
  footer?: ReactNode;
  children: ReactNode;
}) {
  const collapsed = useSidebarCollapsedStore((state) => state.collapsed);
  const [revealed, setRevealed] = useState(false);
  const wrapper = useRef<HTMLDivElement>(null);
  const sidebar = useRef<HTMLDivElement>(null);
  const rail = useRef<HTMLDivElement>(null);
  const footer = useRef<HTMLDivElement>(null);
  const [resizing, setResizing] = useState(false);
  const hidden = collapsed && !revealed;
  const wasCollapsed = useRef(collapsed);
  useLayoutEffect(() => {
    if (wasCollapsed.current === collapsed) return;
    wasCollapsed.current = collapsed;
    const element = wrapper.current;
    const span = sidebar.current?.offsetWidth ?? 0;
    if (!element?.animate || window.matchMedia?.("(prefers-reduced-motion: reduce)").matches)
      return;
    const to = element.offsetWidth;
    const from = collapsed ? to + span : to - span;
    const animation = element.animate([{ width: `${from}px` }, { width: `${to}px` }], slide);
    return () => animation.cancel();
  }, [collapsed]);
  useEffect(() => {
    if (!collapsed) {
      setRevealed(false);
      return;
    }
    let timer: ReturnType<typeof setTimeout> | undefined;
    const contains = (element: HTMLElement | null, x: number, y: number) => {
      const bounds = element?.getBoundingClientRect();
      return Boolean(
        bounds && x >= bounds.left && x < bounds.right && y >= bounds.top && y < bounds.bottom,
      );
    };
    const activeControl =
      ':focus-visible, [aria-haspopup][aria-expanded="true"], [aria-haspopup][data-state="open"]';
    const heldOpen = () =>
      sidebar.current?.querySelector(activeControl) || rail.current?.querySelector(activeControl);
    const move = (x: number, y: number) => {
      const bounds = wrapper.current?.getBoundingClientRect();
      if (!bounds) return;
      const railBounds = rail.current?.getBoundingClientRect();
      const onEdge =
        y >= bounds.top &&
        y < bounds.bottom &&
        (props.side === "left"
          ? x >= (railBounds?.right ?? bounds.left) &&
            x < (railBounds?.right ?? bounds.left) + edgeZone
          : x <= (railBounds?.left ?? bounds.right) &&
            x > (railBounds?.left ?? bounds.right) - edgeZone);
      if (onEdge && !contains(footer.current, x, y)) {
        clearTimeout(timer);
        timer = undefined;
        setRevealed(true);
      } else if (contains(sidebar.current, x, y) || contains(rail.current, x, y) || heldOpen()) {
        clearTimeout(timer);
        timer = undefined;
      } else if (timer === undefined) {
        timer = setTimeout(() => {
          timer = undefined;
          if (!heldOpen()) setRevealed(false);
        }, hideDelayMs);
      }
    };
    const pointer = (event: PointerEvent) => move(event.clientX, event.clientY);
    const nativePointer = (event: Event) => {
      const { x, y } = (event as CustomEvent<{ x: number; y: number }>).detail;
      if (Number.isFinite(x) && Number.isFinite(y)) move(x, y);
    };
    window.addEventListener("pointermove", pointer);
    window.addEventListener("misty:browser-pointer", nativePointer);
    setBrowserPointerTrackingEnabled(true);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("pointermove", pointer);
      window.removeEventListener("misty:browser-pointer", nativePointer);
      setBrowserPointerTrackingEnabled(false);
    };
  }, [collapsed, props.side]);

  useEffect(() => {
    setBrowserWebviewsSuspended(collapsed && revealed, "sidebar-reveal");
    return () => setBrowserWebviewsSuspended(false, "sidebar-reveal");
  }, [collapsed, revealed]);

  useEffect(() => {
    if (props.side !== "left" || !hasTauriInternals()) return;
    const nativeWindow = getCurrentWindow();
    void enableModernWindowStyle(nativeWindow, { x: lightsInset, y: lightsDrop() }).catch(
      () => undefined,
    );
    return () =>
      void enableModernWindowStyle(nativeWindow, trafficLightOffsetDefault).catch(() => undefined);
  }, [props.side]);

  const left = props.side === "left";
  const motion = "duration-[260ms] ease-[cubic-bezier(0.22,1,0.36,1)]";
  const peeking = collapsed && revealed;
  const away = left ? "[transform:translateX(-100%)]" : "[transform:translateX(100%)]";
  return (
    <div
      ref={wrapper}
      className={cn(
        "misty-sidebar-drawer",
        collapsed && props.footer && "grid min-h-0 grid-cols-[minmax(0,1fr)] grid-rows-subgrid",
        "[--sidebar-w:max(calc(var(--spacing)_*_50),min(var(--shell-side-tabs,calc(var(--spacing)*70)),calc(100vw_-_var(--spacing)_*_60)))]",
        props.rail ? "[--rail-w:calc(var(--spacing)*14)]" : "[--rail-w:0px]",
        "relative flex-none",
        collapsed ? "w-[var(--rail-w)]" : "w-[calc(var(--rail-w)_+_var(--sidebar-w))]",
      )}
      data-side={props.side}
      data-collapsed={collapsed || undefined}
      data-revealed={revealed || undefined}
      data-resizing={resizing || undefined}
      style={{ gridColumn: props.gridColumn, gridRow: collapsed && props.footer ? "3 / 5" : 3 }}
    >
      <Surface
        tone="chrome"
        floating={peeking}
        ref={sidebar}
        data-sidebar-panel=""
        data-floating={peeking ? "true" : undefined}
        className={cn(
          "absolute top-0 bottom-0 z-[var(--stack-overlay-raised)] flex w-[var(--sidebar-w)]",
          "pb-[var(--pane-seam-bottom,calc(var(--spacing)*1.5))] transition-[transform,visibility]",
          motion,
          left ? "left-[var(--rail-w)]" : "right-[var(--rail-w)]",
          hidden && cn("pointer-events-none invisible", away),
          peeking && "overflow-hidden",
          resizing && "transition-none",
        )}
        aria-hidden={hidden || undefined}
        inert={hidden ? true : undefined}
      >
        {props.children}
      </Surface>
      {props.rail ? (
        <Surface
          tone="chrome"
          ref={rail}
          className={cn(
            "absolute top-0 bottom-0 z-[var(--stack-overlay-raised)] flex w-[var(--rail-w)]",
            "pb-[var(--pane-seam-bottom,calc(var(--spacing)*1.5))]",
            left ? "left-0" : "right-0",
          )}
        >
          {props.rail}
        </Surface>
      ) : null}
      {props.footer ? (
        <div
          ref={footer}
          data-sidebar-hidden={hidden || undefined}
          className={cn(
            "group/footer pointer-events-none z-[var(--stack-overlay-top)] w-[calc(var(--rail-w)_+_var(--sidebar-w))]",
            collapsed
              ? cn("relative row-start-2", left ? "justify-self-start" : "justify-self-end")
              : cn("absolute bottom-0", left ? "left-0" : "right-0"),
          )}
        >
          {props.footer}
        </div>
      ) : null}
      {hidden ? null : (
        <div
          role="separator"
          aria-orientation="vertical"
          aria-label="Resize sidebar"
          className={cn(
            "absolute top-0 bottom-0 z-[var(--stack-overlay-top)] w-2 cursor-col-resize touch-none",
            left ? "-right-1" : "-left-1",
            peeking &&
              (left ? "translate-x-[var(--sidebar-w)]" : "-translate-x-[var(--sidebar-w)]"),
          )}
          data-side={props.side}
          data-misty-window-drag-block="true"
          onDoubleClick={() => useSidebarWidthStore.getState().reset()}
          onPointerDown={(event) => {
            if (event.button !== 0) return;
            event.preventDefault();
            const handle = event.currentTarget;
            handle.setPointerCapture(event.pointerId);
            const origin = (sidebar.current ?? wrapper.current)?.getBoundingClientRect();
            if (!origin) return;
            if (peeking) useSidebarCollapsedStore.getState().toggle();
            setResizing(true);
            setBrowserWebviewsSuspended(true, "sidebar-resize");
            const move = (e: PointerEvent) => {
              const width = designPx(
                props.side === "left" ? e.clientX - origin.left : origin.right - e.clientX,
              );
              if (width < sidebarWidthMin - sidebarCloseDistance) {
                end();
                setBrowserWebviewsSuspended(true, "sidebar-toggle");
                window.setTimeout(() => setBrowserWebviewsSuspended(false, "sidebar-toggle"), 340);
                if (!useSidebarCollapsedStore.getState().collapsed)
                  useSidebarCollapsedStore.getState().toggle();
                return;
              }
              useSidebarWidthStore.getState().set(width);
            };
            const end = () => {
              handle.removeEventListener("pointermove", move);
              handle.removeEventListener("pointerup", end);
              handle.removeEventListener("pointercancel", end);
              setResizing(false);
              setBrowserWebviewsSuspended(false, "sidebar-resize");
            };
            handle.addEventListener("pointermove", move);
            handle.addEventListener("pointerup", end);
            handle.addEventListener("pointercancel", end);
          }}
        />
      )}
    </div>
  );
}
