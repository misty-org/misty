/** Full-viewport or modal overlays that always stack above native browser pages. */
const modalOverlaySelector = [
  '[data-slot="dialog-content"][data-state="open"]',
  '[data-slot="alert-dialog-content"][data-state="open"]',
  '[role="dialog"][data-state="open"]',
  '[data-slot="sheet-content"][data-state="open"]',
  '[data-slot="workspace-overlay"]',
  '[data-slot="viewport-layer"][role="dialog"]',
  '[data-browser-overlay="modal"]',
].join(",");

/** Anchored floating surfaces (menus, popovers, hover cards, selects, floating side panels). */
const anchoredOverlaySelector = [
  '[data-navigation-tooltip="true"]:not([data-state="closed"])',
  '[data-slot="dropdown-menu-content"][data-state="open"]',
  '[data-slot="dropdown-menu-sub-content"][data-state="open"]',
  '[data-slot="context-menu-content"][data-state="open"]',
  '[data-slot="context-menu-sub-content"][data-state="open"]',
  '[data-slot="menubar-content"][data-state="open"]',
  '[data-slot="popover-content"][data-state="open"]',
  '[data-slot="hover-card-content"][data-state="open"]',
  '[data-slot="select-content"][data-state="open"]',
  '[role="menu"][data-state="open"]',
  '[role="listbox"][data-state="open"]',
  '[data-slot="suggestion-list"]',
  ".misty-side-panel[data-floating]",
  '[data-browser-overlay="true"]',
].join(",");

const tooltipOverlaySelector = '[data-slot="tooltip-content"]:not([data-state="closed"])';
const noticeOverlaySelector = '[data-misty-notification="true"]';
const presentedPageHostSelector = "[data-browser-page-host][data-browser-page-presented]";

/** Shadow and focus-ring halo (px) so native window edges never clip an adjacent popup's shadow. */
const OVERLAP_HALO_PX = 10;

const overlapsWithMargin = (a: DOMRect, b: DOMRect, margin = OVERLAP_HALO_PX) =>
  a.left - margin < b.right &&
  b.left < a.right + margin &&
  a.top - margin < b.bottom &&
  b.top < a.bottom + margin;

function presentedPageRects(root: ParentNode): DOMRect[] {
  if (root === document && !document.documentElement.hasAttribute("data-browser-page-presented")) {
    return [];
  }
  return Array.from(root.querySelectorAll<HTMLElement>(presentedPageHostSelector))
    .filter((host) => !host.closest("[data-tab-kept], [hidden]"))
    .map((host) => host.getBoundingClientRect())
    .filter((rect) => rect.width > 0 && rect.height > 0);
}

/**
 * Before Radix Popper / Floating UI commits its first layout transform, a newly mounted popup
 * can briefly measure 0x0 or offscreen (`bottom <= 0 || right <= 0`). Treat that initial frame
 * as overlapping so CEF drops behind before paint; the reactive ResizeObserver/style hook
 * immediately re-evaluates on the settled frame.
 */
function rectUnsettledOrOverlaps(rect: DOMRect, pages: DOMRect[]): boolean {
  if (rect.width === 0 || rect.height === 0 || rect.bottom <= 0 || rect.right <= 0) {
    return true;
  }
  return pages.some((page) => overlapsWithMargin(rect, page));
}

function anchoredOverlayOverPage(root: ParentNode, pages: DOMRect[]): boolean {
  const overlays = root.querySelectorAll<HTMLElement>(anchoredOverlaySelector);
  if (!overlays.length) return false;
  // When no live page rects are measurable (e.g. detached test roots or pre-presentation),
  // preserve conservative detection so an already-open menu is ready the instant a page lands.
  if (!pages.length) return true;
  return Array.from(overlays).some((overlay) =>
    rectUnsettledOrOverlaps(overlay.getBoundingClientRect(), pages),
  );
}

function tooltipOverPage(root: ParentNode, pages: DOMRect[]): boolean {
  if (!pages.length) return false;
  const tooltips = root.querySelectorAll<HTMLElement>(tooltipOverlaySelector);
  if (!tooltips.length) return false;
  return Array.from(tooltips).some((tooltip) => {
    const rect = tooltip.getBoundingClientRect();
    return (
      rect.width > 0 && rect.height > 0 && pages.some((page) => overlapsWithMargin(rect, page))
    );
  });
}

export function browserBlockingOverlayOpen(root: ParentNode = document): boolean {
  if (root.querySelector(modalOverlaySelector) !== null) return true;
  const pages = presentedPageRects(root);
  return anchoredOverlayOverPage(root, pages) || tooltipOverPage(root, pages);
}

export function browserNoticeShown(root: ParentNode = document): boolean {
  const notices = root.querySelectorAll<HTMLElement>(noticeOverlaySelector);
  if (!notices.length) return false;
  const pages = presentedPageRects(root);
  if (!pages.length) return true;
  return Array.from(notices).some((notice) =>
    rectUnsettledOrOverlaps(notice.getBoundingClientRect(), pages),
  );
}

const trackedGeometrySelector = [
  presentedPageHostSelector,
  anchoredOverlaySelector,
  tooltipOverlaySelector,
  noticeOverlaySelector,
  "[data-radix-popper-content-wrapper]",
].join(",");

/** Returns all live browser hosts and active floating overlays whose geometry affects overlap. */
export function collectTrackedOverlayElements(root: ParentNode = document): Element[] {
  return Array.from(root.querySelectorAll(trackedGeometrySelector));
}

const overlayMatchSelector = [
  modalOverlaySelector,
  anchoredOverlaySelector,
  tooltipOverlaySelector,
  noticeOverlaySelector,
  "[data-browser-page-host]",
  "[data-radix-popper-content-wrapper]",
  "[data-radix-portal]",
  "[data-browser-overlay]",
  "[data-navigation-tooltip]",
].join(",");

/** Fast O(1)-ish check for whether a mutated DOM node can affect browser overlay stacking. */
export function isOverlayRelevantNode(node: Node): boolean {
  if (!(node instanceof Element)) return false;
  if (node.matches(overlayMatchSelector)) return true;
  return node.querySelector(overlayMatchSelector) !== null;
}
