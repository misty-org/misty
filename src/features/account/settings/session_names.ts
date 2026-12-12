import type { AccountSessionRow } from "@/features/account/api/account_types";

export const platformNames: Record<string, string> = {
  macos: "macOS",
  windows: "Windows",
  linux: "Linux",
  ios: "iPhone",
  android: "Android",
  web: "Browser",
};

export const sessionName = (session: Pick<AccountSessionRow, "name" | "platform">) =>
  session.name.trim() || platformNames[session.platform] || "Unknown device";
