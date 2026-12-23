// The wallpaper is a sibling of the app panes, so transparent ancestors alone
// cannot expose the native browser when it is stacked below the renderer.
export function syncBrowserBackdrop() {
  const backdrop = document.querySelector<HTMLElement>("[data-content-backdrop]");
  if (!backdrop) return;
  const hosts = document.querySelectorAll<HTMLElement>(
    "[data-browser-page-host][data-browser-page-presented]",
  );
  if (!hosts.length) {
    backdrop.style.removeProperty("clip-path");
    return;
  }
  const frame = backdrop.getBoundingClientRect();
  if (!frame.width || !frame.height) return;
  const sx = backdrop.offsetWidth / frame.width;
  const sy = backdrop.offsetHeight / frame.height;
  const holes: string[] = [];
  for (const host of hosts) {
    if (host.closest("[data-tab-kept], [hidden]")) continue;
    const box = host.getBoundingClientRect();
    const left = Math.max(0, box.left - frame.left) * sx;
    const top = Math.max(0, box.top - frame.top) * sy;
    const right = Math.min(frame.width, box.right - frame.left) * sx;
    const bottom = Math.min(frame.height, box.bottom - frame.top) * sy;
    if (left < right && top < bottom) holes.push(`M${left} ${top}H${right}V${bottom}H${left}Z`);
  }
  backdrop.style.clipPath = holes.length
    ? `path(evenodd, "M0 0H${backdrop.offsetWidth}V${backdrop.offsetHeight}H0Z${holes.join("")}")`
    : "";
}
