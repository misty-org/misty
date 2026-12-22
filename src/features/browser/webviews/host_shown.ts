export function hostShown(host: HTMLElement): boolean {
  // A modal can mark the underlying panel aria-hidden or inert. Neither
  // removes its pixels. Only park the native child when its layout goes away.
  if (host.closest("[data-tab-kept], [hidden], [role=tabpanel].hidden")) return false;
  return (
    typeof host.checkVisibility !== "function" || host.checkVisibility({ visibilityProperty: true })
  );
}
