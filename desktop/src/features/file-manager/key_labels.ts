// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { desktopOs } from "@/shared/platform/desktop_os";

export { filesLabels as keys } from "./files_labels";

export const isMac = desktopOs() === "macos";
