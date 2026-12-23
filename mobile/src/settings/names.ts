import type { NotifyFor } from "@/model/account_types";
import type { Theme } from "@/model/account_store";
import { expo } from "../../app.json";

export const appVersion = expo.version;
export const notifyForNames: Record<NotifyFor, string> = { mentions: "Mentions", all: "All", off: "Off" };
export const themeNames: Record<Theme, string> = { system: "System", light: "Light", dark: "Dark" };
