import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { sidebarWidthMin, useSidebarWidthStore } from "@/shell/sidebarWidth";
import { useSidebarCollapsedStore } from "@/shell/sidebarCollapsed";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  enableModernWindowStyle,
  trafficLightOffsetDefault,
  trafficLightRestY,
} from "@/native/runtime";
import { setBrowserWebviewsSuspended } from "@/features/app-windows";
import { cn, Surface } from "@misty-ui/desktop";
import { designPx } from "@misty-ui/desktop";
import {
  dockingMotion,
  windowToolbarCenter,
} from "@/desktop/shell/DesktopLayout/panes/dockingGeometry";

const lightsInset = 2;

const edgeZone = 8;
const hideDelayMs = 180;
const sidebarCloseDistance = 70;

export function SidebarDrawer(props: {
  side: "left" | "right";
  gridColumn: number;
  rail?: ReactNode;
  railOnly?: boolean;
  footer?: ReactNode;
  children: ReactNode;
}) {
  const preference = useSidebarCollapsedStore((state) => state.collapsed);
  const collapsed = props.railOnly || preference;
  const [revealed, setRevealed] = useState(false);
  const wrapper = useRef<HTMLDivElement>(null);
  const sidebar = useRef<HTMLDivElement>(null);
  const rail = useRef<HTMLDivElement>(null);
  const footer = useRef<HTMLDivElement>(null);
  const [resizing, setResizing] = useState(false);
  const hidden = props.railOnly || (collapsed && !revealed);
  const wasPreferred = useRef(preference);
  const slide = useRef<Animation | null>(null);
  useLayoutEffect(() => () => slide.current?.cancel(), []);
  useLayoutEffect(() => {
    // Only hiding or showing the sidebar slides. Going to a page without one opens that page at its
    // own size at once, since a slide would lay the whole page out again on every frame.
    const toggled = !props.railOnly && wasPreferred.current !== preference;
    wasPreferred.current = preference;
    const element = wrapper.current;
    if (!element?.animate) return;
    // Reverse a rapid toggle from the painted edge, not the previous endpoint.
    const current =
      slide.current?.playState === "running" ? parseFloat(getComputedStyle(element).width) : null;
    slide.current?.cancel();
    slide.current = null;
    if (!toggled || resizing || window.matchMedia?.("(prefers-reduced-motion: reduce)").matches)
      return;
    const span = sidebar.current ? parseFloat(getComputedStyle(sidebar.current).width) : 0;
    const to = parseFloat(getComputedStyle(element).width);
    const from = current ?? (collapsed ? to + span : to - span);
    if (!span || from === to) return;
    slide.current = element.animate([{ width: `${from}px` }, { width: `${to}px` }], {
      ...dockingMotion,
      duration: dockingMotion.duration * Math.min(1, Math.abs(to - from) / span),
    });
  }, [collapsed, preference, props.railOnly, resizing]);
  useEffect(() => {
    if (!collapsed || props.railOnly) {
      setRevealed(false);
      return;
    }
    let timer: ReturnType<typeof setTimeout> | undefined;
    let isRevealed = false;
    const setRevealedTracked = (next: boolean) => {
      isRevealed = next;
      setRevealed(next);
    };
    const contains = (element: HTMLElement | null, x: number, y: number) => {
      const bounds = element?.getBoundingClientRect();
      return Boolean(
        bounds && x >= bounds.left && x < bounds.right && y >= bounds.top && y < bounds.bottom,
      );
    };
    const popup = '[aria-haspopup][aria-expanded="true"]';
    const activeControl = `:focus-visible, ${popup}, [aria-haspopup][data-state="open"]`;
    const heldOpen = () =>
      sidebar.current?.querySelector(activeControl) || rail.current?.querySelector(activeControl);
    const move = (x: number, y: number) => {
      // Fast-path skip when collapsed drawer is closed and pointer is far from the screen edge.
      if (!isRevealed) {
        if (props.side === "left" && x > 140) return;
        if (props.side === "right" && x < window.innerWidth - 140) return;
      }
      const bounds = wrapper.current?.getBoundingClientRect();
      if (!bounds) return;
      const floatingRail = rail.current?.querySelector<HTMLElement>("[data-app-rail-auto-hide]");
      const railBounds =
        floatingRail?.querySelector("[data-app-rail-surface]")?.getBoundingClientRect() ??
        rail.current?.getBoundingClientRect();
      // Let the rail own its edge until it is visible. Opening both surfaces on
      // one hover covers the list and intercepts navigation.
      const onEdge =
        floatingRail?.dataset.appRailAutoHide !== "hidden" &&
        y >= bounds.top &&
        y < (sidebar.current?.getBoundingClientRect().bottom ?? bounds.bottom) &&
        (props.side === "left"
          ? x >= (railBounds?.right ?? bounds.left) &&
            x < (railBounds?.right ?? bounds.left) + edgeZone
          : x <= (railBounds?.left ?? bounds.right) &&
            x > (railBounds?.left ?? bounds.right) - edgeZone);
      if (onEdge && !rail.current?.querySelector(popup) && !contains(footer.current, x, y)) {
        clearTimeout(timer);
        timer = undefined;
        setRevealedTracked(true);
      } else if (contains(sidebar.current, x, y) || contains(rail.current, x, y) || heldOpen()) {
        clearTimeout(timer);
        timer = undefined;
      } else if (timer === undefined) {
        timer = setTimeout(() => {
          timer = undefined;
          if (!heldOpen()) setRevealedTracked(false);
        }, hideDelayMs);
      }
    };
    const pointer = (event: PointerEvent) => move(event.clientX, event.clientY);
    window.addEventListener("pointermove", pointer);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("pointermove", pointer);
    };
  }, [collapsed, props.side, props.railOnly]);

  useEffect(() => {
    setBrowserWebviewsSuspended(collapsed && revealed && !props.railOnly, "sidebar-reveal");
    return () => setBrowserWebviewsSuspended(false, "sidebar-reveal");
  }, [collapsed, revealed, props.railOnly]);

  useEffect(() => {
    if (props.side !== "left" || !hasTauriInternals()) return;
    const nativeWindow = getCurrentWindow();
    const shell = wrapper.current?.closest<HTMLElement>(".misty-docking-frame") ?? null;
    const center = windowToolbarCenter(shell);
    const y = center === null ? trafficLightOffsetDefault.y : center - trafficLightRestY;
    void enableModernWindowStyle(nativeWindow, {
      x: trafficLightOffsetDefault.x + lightsInset,
      y,
    }).catch(() => undefined);
    return () =>
      void enableModernWindowStyle(nativeWindow, trafficLightOffsetDefault).catch(() => undefined);
  }, [props.side]);

  const left = props.side === "left";
  const peeking = collapsed && revealed && !props.railOnly;
  return (
    <div
      ref={wrapper}
      className={cn(
        "misty-sidebar-drawer",
        "grid min-h-0 grid-cols-[minmax(0,1fr)] grid-rows-[minmax(0,1fr)_auto]",
        "[--sidebar-w:max(var(--sidebar-min),min(var(--shell-side-tabs,calc(var(--spacing)*70)),calc(100vw_-_var(--spacing)_*_60)))]",
        props.rail ? "[--rail-w:var(--app-rail-width,var(--app-rail-size))]" : "[--rail-w:0px]",
        "relative flex-none",
        collapsed ? "w-[var(--rail-w)]" : "w-[calc(var(--rail-w)_+_var(--sidebar-w))]",
      )}
      data-side={props.side}
      data-collapsed={collapsed || undefined}
      data-revealed={revealed || undefined}
      data-resizing={resizing || undefined}
      style={{ gridColumn: props.gridColumn, gridRow: props.rail ? "3 / -1" : 3 }}
    >
      <Surface
        tone="chrome"
        ref={sidebar}
        data-sidebar-panel=""
        data-floating={peeking ? "true" : undefined}
        className={cn(
          "absolute top-0 z-[var(--stack-overlay-raised)] flex w-[var(--sidebar-w)]",
          props.rail ? "bottom-[var(--shell-status-height,0px)]" : "bottom-0",
          "pb-[var(--pane-seam-bottom,calc(var(--spacing)*1.5))]",
          // The docked panel follows the moving grid seam exactly. Only a hover
          // reveal slides over a tab without taking the tab's width.
          left ? "right-0" : "left-0",
          "transition-transform duration-[var(--shell-motion-duration,150ms)] ease-[var(--shell-motion-easing,cubic-bezier(0.16,1,0.3,1))] motion-reduce:transition-none",
          hidden && "pointer-events-none overflow-hidden",
          peeking && (left ? "[transform:translateX(100%)]" : "[transform:translateX(-100%)]"),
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
          data-rail-slot=""
          className={cn(
            "absolute top-0 bottom-0 z-[var(--stack-overlay-top)] flex w-[var(--rail-w)]",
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
            "group/footer pointer-events-none relative row-start-2 z-[var(--stack-overlay-top)]",
            hidden && props.rail
              ? "w-[var(--rail-w)]"
              : "w-[calc(var(--rail-w)_+_var(--sidebar-w))]",
            left ? "justify-self-start" : "justify-self-end",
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
            "absolute top-0 z-[var(--stack-overlay-top)] w-2 cursor-col-resize touch-none",
            props.rail ? "bottom-[var(--shell-status-height,0px)]" : "bottom-0",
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
            const shell = wrapper.current?.closest<HTMLElement>(".misty-docking-frame") ?? null;
            let pendingWidth: number | null = null;
            const move = (e: PointerEvent) => {
              const width = designPx(
                props.side === "left" ? e.clientX - origin.left : origin.right - e.clientX,
              );
              if (width < sidebarWidthMin - sidebarCloseDistance) {
                pendingWidth = null;
                end();
                setBrowserWebviewsSuspended(true, "sidebar-toggle");
                window.setTimeout(
                  () => setBrowserWebviewsSuspended(false, "sidebar-toggle"),
                  dockingMotion.duration + 40,
                );
                if (!useSidebarCollapsedStore.getState().collapsed)
                  useSidebarCollapsedStore.getState().toggle();
                return;
              }
              const clamped = Math.min(480, Math.max(sidebarWidthMin, Math.round(width)));
              pendingWidth = clamped;
              if (shell) {
                shell.style.setProperty("--shell-side-tabs", `${clamped}px`);
              } else {
                useSidebarWidthStore.getState().set(clamped);
              }
            };
            const end = () => {
              handle.removeEventListener("pointermove", move);
              handle.removeEventListener("pointerup", end);
              handle.removeEventListener("pointercancel", end);
              if (pendingWidth !== null) {
                useSidebarWidthStore.getState().set(pendingWidth);
                pendingWidth = null;
              }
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
