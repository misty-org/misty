import type { SpaceNotices } from "@misty/work/spaces/message_notices";
import type { Theme } from "@/model/account_store";
import type { Tab } from "@/shell/home_tab";
import { expo } from "../../app.json";

export const appVersion = expo.version;
export const notifyForNames: Record<SpaceNotices, string> = { mentions: "Mentions", all: "All", off: "Off" };
export const themeNames: Record<Theme, string> = { system: "System", light: "Light", dark: "Dark" };
/** The pages Misty can open on. */
export const startNames: Record<Tab, string> = { bots: "Bots", work: "Work", tasks: "Tasks", social: "Social", library: "Library" };
