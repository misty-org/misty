import { expect, type Page } from "@playwright/test";

export const IPHONE_17_PRO_VIEWPORT = {
  width: 393,
  height: 852,
  insetTop: 59,
  insetBottom: 34,
  insetLeft: 0,
  insetRight: 0,
  keyboardOpenHeight: 336,
} as const;

export interface GeometryCheckOptions {
  /** Safe-area top inset in CSS px (default: 59). */
  insetTop?: number;
  /** Safe-area bottom inset in CSS px (default: 34). */
  insetBottom?: number;
  /** On-screen keyboard height in CSS px (default: 0). */
  keyboardHeight?: number;
  /** Viewport width in CSS px (default: 393). */
  viewportWidth?: number;
  /** Viewport height in CSS px (default: 852). */
  viewportHeight?: number;
  /** Minimum effective touch target dimension in CSS px (default: 36; iOS --touch-hit is 40). */
  minTouchTarget?: number;
  /** Check that interactive controls do not sit behind the floating TabBar when visible. */
  checkTabBar?: boolean;
  /** Check pairwise overlap between visible interactive controls. */
  checkOverlap?: boolean;
  /** Check touch target sizes on visible interactive controls. */
  checkTouchTargets?: boolean;
  /** Optional label for clearer failure diagnostics. */
  screenName?: string;
}

export interface GeometryViolation {
  kind:
    | "horizontal-overflow"
    | "under-inset-top"
    | "under-inset-bottom"
    | "under-keyboard"
    | "behind-tab-bar"
    | "overlap"
    | "touch-target-too-small";
  message: string;
}

export interface GeometryReport {
  checkedCount: number;
  scrollWidth: number;
  clientWidth: number;
  tabBarVisible: boolean;
  violations: GeometryViolation[];
}

/**
 * Sets iOS device safe-area insets and keyboard height on `:root` and dispatches
 * `misty:frame` so both CSS variables and JS `useDeviceFrame` / `useKeyboardInset`
 * hooks update synchronously.
 */
export async function setDeviceInsets(
  page: Page,
  opts: {
    insetTop?: number;
    insetBottom?: number;
    insetLeft?: number;
    insetRight?: number;
    keyboardHeight?: number;
  } = {},
): Promise<void> {
  const top = opts.insetTop ?? IPHONE_17_PRO_VIEWPORT.insetTop;
  const bottom = opts.insetBottom ?? IPHONE_17_PRO_VIEWPORT.insetBottom;
  const left = opts.insetLeft ?? IPHONE_17_PRO_VIEWPORT.insetLeft;
  const right = opts.insetRight ?? IPHONE_17_PRO_VIEWPORT.insetRight;
  const keyboard = opts.keyboardHeight ?? 0;

  await page.evaluate(
    ({ top, bottom, left, right, keyboard }) => {
      const root = document.documentElement;
      root.style.setProperty("--inset-top", `${top}px`);
      root.style.setProperty("--inset-bottom", `${bottom}px`);
      root.style.setProperty("--inset-left", `${left}px`);
      root.style.setProperty("--inset-right", `${right}px`);
      root.style.setProperty("--keyboard-h", `${keyboard}px`);

      const current = (window as unknown as { __mistyFrame?: Record<string, unknown> })
        .__mistyFrame;
      const seq = typeof current?.seq === "number" ? current.seq + 1 : 1;
      (window as unknown as { __mistyFrame?: Record<string, unknown> }).__mistyFrame = {
        ...(current ?? {}),
        seq,
        top,
        right,
        bottom,
        left,
        keyboard,
        keyboardMs: 0,
        keyboardCurve: "ios",
        gestureLeft: 0,
        gestureRight: 0,
        boldText: false,
        contrast: "standard",
        crossFade: false,
        reduceMotion: true,
        longPressMs: 400,
        osMajor: 19,
        push: "ready",
      };
      window.dispatchEvent(new CustomEvent("misty:frame"));
    },
    { top, bottom, left, right, keyboard },
  );

  // Allow React state updates and layout to settle.
  await page.evaluate(
    () =>
      new Promise<void>((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve())),
      ),
  );
}

/**
 * Evaluates all Layer 2 mobile geometry invariants on the current page state
 * and returns a structured report without throwing.
 */
export async function inspectMobileGeometry(
  page: Page,
  options: GeometryCheckOptions = {},
): Promise<GeometryReport> {
  const insetTop = options.insetTop ?? IPHONE_17_PRO_VIEWPORT.insetTop;
  const insetBottom = options.insetBottom ?? IPHONE_17_PRO_VIEWPORT.insetBottom;
  const keyboardHeight = options.keyboardHeight ?? 0;
  const viewportWidth = options.viewportWidth ?? IPHONE_17_PRO_VIEWPORT.width;
  const viewportHeight = options.viewportHeight ?? IPHONE_17_PRO_VIEWPORT.height;
  const minTouchTarget = options.minTouchTarget ?? 36;
  const checkTabBar = options.checkTabBar ?? true;
  const checkOverlap = options.checkOverlap ?? true;
  const checkTouchTargets = options.checkTouchTargets ?? true;

  return page.evaluate(
    ({
      insetTop,
      insetBottom,
      keyboardHeight,
      viewportWidth,
      viewportHeight,
      minTouchTarget,
      checkTabBar,
      checkOverlap,
      checkTouchTargets,
    }) => {
      const violations: GeometryViolation[] = [];

      const scrollWidth = document.documentElement.scrollWidth;
      const clientWidth = document.documentElement.clientWidth;
      if (scrollWidth > clientWidth + 1) {
        violations.push({
          kind: "horizontal-overflow",
          message: `Horizontal overflow detected: scrollWidth (${scrollWidth}) > clientWidth (${clientWidth}) + 1`,
        });
      }

      const isElementVisible = (el: Element): boolean => {
        let cur: Element | null = el;
        while (cur && cur !== document.documentElement) {
          if (cur.hasAttribute("hidden") || cur.hasAttribute("inert")) return false;
          if (cur.getAttribute("aria-hidden") === "true") return false;
          const style = getComputedStyle(cur);
          if (
            style.display === "none" ||
            style.visibility === "hidden" ||
            style.visibility === "collapse" ||
            Number.parseFloat(style.opacity) === 0
          ) {
            return false;
          }
          cur = cur.parentElement;
        }
        const ownStyle = getComputedStyle(el);
        if (ownStyle.pointerEvents === "none") return false;
        const rect = el.getBoundingClientRect();
        if (rect.width <= 0 || rect.height <= 0) return false;
        if (
          rect.bottom <= 0 ||
          rect.top >= viewportHeight ||
          rect.right <= 0 ||
          rect.left >= viewportWidth
        ) {
          return false;
        }

        // Check if completely clipped by a scrolling/hidden ancestor.
        let parent = el.parentElement;
        while (parent && parent !== document.documentElement) {
          const ps = getComputedStyle(parent);
          const clipsY =
            ps.overflowY === "hidden" ||
            ps.overflowY === "clip" ||
            ps.overflowY === "auto" ||
            ps.overflowY === "scroll";
          const clipsX =
            ps.overflowX === "hidden" ||
            ps.overflowX === "clip" ||
            ps.overflowX === "auto" ||
            ps.overflowX === "scroll";
          if (clipsY || clipsX) {
            const pr = parent.getBoundingClientRect();
            if (clipsY && (rect.bottom <= pr.top + 1 || rect.top >= pr.bottom - 1)) return false;
            if (clipsX && (rect.right <= pr.left + 1 || rect.left >= pr.right - 1)) return false;
          }
          parent = parent.parentElement;
        }
        return true;
      };

      const describe = (el: Element): string => {
        const tag = el.tagName.toLowerCase();
        const role = el.getAttribute("role");
        const ariaLabel = el.getAttribute("aria-label");
        const text = (el.textContent ?? "").trim().replace(/\s+/g, " ").slice(0, 40);
        const slot = el.getAttribute("data-slot");
        const id = el.id ? `#${el.id}` : "";
        const label = ariaLabel || text || slot || "";
        return `${tag}${id}${role ? `[role=${role}]` : ""}${label ? `("${label}")` : ""}`;
      };

      // If a modal dialog/sheet is open and visible, scope interactive checks to the topmost dialog.
      const visibleDialogs = Array.from(document.querySelectorAll('[role="dialog"]')).filter(
        isElementVisible,
      );
      const activeScope: ParentNode =
        visibleDialogs.length > 0 ? visibleDialogs[visibleDialogs.length - 1]! : document;

      // Floating TabBar detection (only relevant when no modal sheet/dialog covers the page).
      const tabBarEl =
        visibleDialogs.length === 0 ? document.querySelector('[data-slot="tab-bar"]') : null;
      const tabBarVisible = Boolean(tabBarEl && isElementVisible(tabBarEl));
      const tabBarRect = tabBarVisible && tabBarEl ? tabBarEl.getBoundingClientRect() : null;

      const INTERACTIVE_SELECTOR =
        'button, a, input, textarea, select, [role="button"], [role="tab"]';

      const candidates = Array.from(activeScope.querySelectorAll(INTERACTIVE_SELECTOR)).filter(
        (el) => {
          if (el.hasAttribute("disabled") || el.getAttribute("aria-disabled") === "true") {
            return false;
          }
          return isElementVisible(el);
        },
      );

      // Measure effective touch hit size (accounting for [data-touch-hit]::after hit expansion).
      const effectiveHitSize = (el: Element, rect: DOMRect): { width: number; height: number } => {
        let width = rect.width;
        let height = rect.height;
        const after = getComputedStyle(el, "::after");
        if (after && after.content && after.content !== "none" && after.position === "absolute") {
          const aw = Number.parseFloat(after.width);
          const ah = Number.parseFloat(after.height);
          if (Number.isFinite(aw)) width = Math.max(width, aw);
          if (Number.isFinite(ah)) height = Math.max(height, ah);
        }
        return { width, height };
      };

      const hasScrollRoomBelow = (el: Element): boolean => {
        let cur = el.parentElement;
        while (cur && cur !== document.documentElement) {
          const cs = getComputedStyle(cur);
          if (
            (cs.overflowY === "auto" || cs.overflowY === "scroll") &&
            cur.scrollHeight > cur.clientHeight + 2
          ) {
            const remaining = cur.scrollHeight - cur.clientHeight - cur.scrollTop;
            if (remaining > 2) return true;
          }
          cur = cur.parentElement;
        }
        return false;
      };

      const isInputAdornmentPair = (
        a: Element,
        b: Element,
        aRect: DOMRect,
        bRect: DOMRect,
      ): boolean => {
        const [inputEl, btnEl, inputRect, btnRect] =
          a.tagName === "INPUT" && b.tagName === "BUTTON"
            ? [a, b, aRect, bRect]
            : b.tagName === "INPUT" && a.tagName === "BUTTON"
              ? [b, a, bRect, aRect]
              : [null, null, null, null];
        if (!inputEl || !btnEl || !inputRect || !btnRect) return false;
        const wrapper = inputEl.parentElement;
        if (!wrapper || !wrapper.contains(btnEl)) return false;
        return (
          btnRect.top >= inputRect.top - 2 &&
          btnRect.bottom <= inputRect.bottom + 2 &&
          btnRect.left >= inputRect.left - 2 &&
          btnRect.right <= inputRect.right + 2
        );
      };

      const measured = candidates.map((el) => ({
        el,
        rect: el.getBoundingClientRect(),
        desc: describe(el),
        inTabBar: Boolean(tabBarEl && tabBarEl.contains(el)),
        scrollableBelow: hasScrollRoomBelow(el),
      }));

      const bottomBoundary =
        keyboardHeight > 0 ? viewportHeight - keyboardHeight : viewportHeight - insetBottom;

      for (const item of measured) {
        const { el, rect, desc, inTabBar, scrollableBelow } = item;

        // 1a. Top safe-area inset check
        if (rect.top < insetTop - 1) {
          violations.push({
            kind: "under-inset-top",
            message: `${desc} sits under --inset-top (${insetTop}px): rect.top=${rect.top.toFixed(1)}`,
          });
        }

        // 1b. Bottom safe-area inset / keyboard check
        // Skip items mid-scroll inside a scrollable container that still has scroll room below.
        if (!scrollableBelow) {
          if (keyboardHeight > 0) {
            if (rect.bottom > bottomBoundary + 1) {
              violations.push({
                kind: "under-keyboard",
                message: `${desc} sits under --keyboard-h (${keyboardHeight}px, limit ${bottomBoundary}px): rect.bottom=${rect.bottom.toFixed(1)}`,
              });
            }
          } else if (rect.bottom > viewportHeight - insetBottom + 1) {
            violations.push({
              kind: "under-inset-bottom",
              message: `${desc} sits under --inset-bottom (${insetBottom}px, limit ${viewportHeight - insetBottom}px): rect.bottom=${rect.bottom.toFixed(1)}`,
            });
          }
        }

        // 1c. Behind floating TabBar check
        if (checkTabBar && tabBarRect && !inTabBar && !scrollableBelow) {
          const overlapX =
            Math.min(rect.right, tabBarRect.right) - Math.max(rect.left, tabBarRect.left);
          const overlapY =
            Math.min(rect.bottom, tabBarRect.bottom) - Math.max(rect.top, tabBarRect.top);
          if (overlapX > 1 && overlapY > 1) {
            violations.push({
              kind: "behind-tab-bar",
              message: `${desc} sits behind floating TabBar (el=[${rect.left.toFixed(0)},${rect.top.toFixed(0)},${rect.right.toFixed(0)},${rect.bottom.toFixed(0)}], tabBar=[${tabBarRect.left.toFixed(0)},${tabBarRect.top.toFixed(0)},${tabBarRect.right.toFixed(0)},${tabBarRect.bottom.toFixed(0)}])`,
            });
          }
        }

        // 4. Touch target size check (inline prose links are exempt per WCAG 2.5.8).
        if (checkTouchTargets && el.getAttribute("data-slot") !== "inline-link") {
          const hit = effectiveHitSize(el, rect);
          const minDim = Math.min(hit.width, hit.height);
          if (minDim < minTouchTarget - 0.5) {
            violations.push({
              kind: "touch-target-too-small",
              message: `${desc} touch target too small: ${hit.width.toFixed(1)}x${hit.height.toFixed(1)}px (visual ${rect.width.toFixed(1)}x${rect.height.toFixed(1)}px, min ${minTouchTarget}px)`,
            });
          }
        }
      }

      // 3. Pairwise overlap check between visible interactive controls (ignoring ancestor/descendant pairs).
      if (checkOverlap) {
        for (let i = 0; i < measured.length; i++) {
          for (let j = i + 1; j < measured.length; j++) {
            const a = measured[i]!;
            const b = measured[j]!;
            if (a.el.contains(b.el) || b.el.contains(a.el)) continue;
            if ((a.inTabBar && b.scrollableBelow) || (b.inTabBar && a.scrollableBelow)) continue;
            if (isInputAdornmentPair(a.el, b.el, a.rect, b.rect)) continue;

            const overlapX = Math.min(a.rect.right, b.rect.right) - Math.max(a.rect.left, b.rect.left);
            const overlapY = Math.min(a.rect.bottom, b.rect.bottom) - Math.max(a.rect.top, b.rect.top);
            if (overlapX > 1 && overlapY > 1) {
              violations.push({
                kind: "overlap",
                message: `${a.desc} overlaps ${b.desc} by ${overlapX.toFixed(1)}x${overlapY.toFixed(1)}px`,
              });
            }
          }
        }
      }

      return {
        checkedCount: measured.length,
        scrollWidth,
        clientWidth,
        tabBarVisible,
        violations,
      };
    },
    {
      insetTop,
      insetBottom,
      keyboardHeight,
      viewportWidth,
      viewportHeight,
      minTouchTarget,
      checkTabBar,
      checkOverlap,
      checkTouchTargets,
    },
  );
}

/**
 * Runs all mobile geometry assertions and fails with a detailed, human-readable
 * report if any invariant is violated.
 */
export async function assertMobileGeometry(
  page: Page,
  options: GeometryCheckOptions = {},
): Promise<GeometryReport> {
  const report = await inspectMobileGeometry(page, options);
  const label = options.screenName ? `[${options.screenName}] ` : "";
  expect(
    report.violations,
    `${label}Mobile geometry violations (${report.violations.length}):\n` +
      report.violations.map((v) => `  - [${v.kind}] ${v.message}`).join("\n"),
  ).toEqual([]);
  expect(
    report.checkedCount,
    `${label}Expected at least 1 visible interactive control on screen`,
  ).toBeGreaterThan(0);
  return report;
}
