// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { desktopOs } from "@/shared/platform/desktopOs";

export { filesLabels as keys } from "./filesLabels";

export const isMac = desktopOs() === "macos";
