import { glyphSlotClass } from "@misty-ui/desktop";
// All leading slots share the same width even when an identity face is larger.
export const sidebarMarkSlotClass = [
  glyphSlotClass,
  "opacity-70 transition-opacity",
  "group-hover/nav-row:opacity-100 group-aria-[current=page]/nav-row:opacity-100",
].join(" ");

export const faceSlotClass = glyphSlotClass;

export const chatSectionClass = "flex flex-none flex-col gap-0.5";
