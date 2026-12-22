export const navigatorMotionClass =
  "duration-[var(--shell-motion-duration,150ms)] ease-[var(--shell-motion-easing,cubic-bezier(0.16,1,0.3,1))] motion-reduce:transition-none";

export { markSlotClass } from "@/shared/lib/mark_slot";

export {
  sidebarMarkSlotClass,
  faceSlotClass,
  chatSectionClass,
} from "@/features/spaces/chat/sidebar/styles";

export const profileDockClass = [
  "group/profile relative grid size-12 shrink-0 place-items-center rounded-full border-0 bg-transparent p-0",
  "outline-none shadow-none transition-colors hover:bg-transparent",
].join(" ");

export const desktopTitlebarNavigationInset = 84;
export const windowsTitlebarControlsFallbackWidth = 138;

export function desktopTitlebarNavigationGeometry(
  appZoom: number,
  inset = desktopTitlebarNavigationInset,
): {
  left: number;
  scale: number;
} {
  const zoom = Number.isFinite(appZoom) && appZoom > 0 ? appZoom : 1;
  return {
    left: inset / zoom,
    scale: 1 / zoom,
  };
}

export const windowsStandardControlsClass = [
  "misty-windows-standard-controls pointer-events-auto absolute right-0 top-0 z-[3] flex",
  "h-[var(--shell-titlebar,calc(var(--spacing)*9.5))] w-max flex-nowrap items-stretch",
].join(" ");
export const windowsStandardControlButtonClass =
  "grid w-11.5 shrink-0 place-items-center rounded-none border-0 bg-transparent p-0 transition-colors";
export const windowsCloseControlButtonClass = [
  windowsStandardControlButtonClass,
  "hover:bg-window-close hover:text-white active:bg-window-close/90 active:text-white",
].join(" ");
export const windowsInlineControlsClass = "ml-1 flex shrink-0 items-center gap-0.5";
export const windowsInlineControlButtonClass =
  "grid h-8 w-10 shrink-0 place-items-center rounded-md border-0 bg-transparent p-0 transition-colors";
export const windowsInlineCloseButtonClass = [
  windowsInlineControlButtonClass,
  "hover:bg-window-close hover:text-white active:bg-window-close/90 active:text-white",
].join(" ");
export const windowsSystemGlyphClass =
  "font-['Segoe_Fluent_Icons','Segoe_MDL2_Assets'] text-window-glyph leading-none font-normal";
