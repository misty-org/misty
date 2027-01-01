import type { SpaceNotices } from "@misty/live/spaces/messageNotices";
import type { Theme } from "@/state/accountStore";
import type { StartTab } from "@/app/shell/homeTab";
import { expo } from "../../../app.json";

export const appVersion = expo.version;
export const notifyForNames: Record<SpaceNotices, string> = { mentions: "Mentions", all: "All", off: "Off" };
export const themeNames: Record<Theme, string> = { system: "System", light: "Light", dark: "Dark" };
/** The pages Misty can open on. */
export const startNames: Record<StartTab, string> = { build: "Build", inbox: "Inbox", social: "Social" };
