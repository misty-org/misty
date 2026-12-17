import type { HubColorTheme, HubShape } from "./hub_api";
import cloud2d from "./assets/core_2d_cloud.png";
import squircle2d from "./assets/core_2d_squircle.png";
import cone2d from "./assets/core_2d_cone.png";
import orb2d from "./assets/core_2d_orb.png";
import blob2d from "./assets/core_2d_blob.png";

export type HubLayerId = "character" | "brain" | "voice" | "memory" | "skills";

export const spriteByShape: Record<HubShape, string> = {
  cloud: cloud2d,
  squircle: squircle2d,
  cone: cone2d,
  circle: orb2d,
  blob: blob2d,
};

export const hueShiftByColor: Record<HubColorTheme, string> = {
  blue: "",
  violet: "hue-rotate-60",
  green: "-hue-rotate-30",
  amber: "hue-rotate-180",
  pink: "hue-rotate-90",
};
