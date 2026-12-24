import type { Session, Showing } from "@/model/account_types";

const minute = 60_000;

/** "5 minutes ago", as the desktop says it. */
export function agoText(at: number) {
  const minutes = Math.floor((Date.now() - at) / minute);
  if (minutes < 2) return "just now";
  if (minutes < 60) return `${minutes} minutes ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return hours === 1 ? "an hour ago" : `${hours} hours ago`;
  const days = Math.floor(hours / 24);
  if (days < 30) return days === 1 ? "yesterday" : `${days} days ago`;
  return new Date(at).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}
export const activeText = (at: number) => (Date.now() - at < 2 * minute ? "Active now" : `Active ${agoText(at)}`);

const platforms: Record<string, string> = { macos: "macOS", windows: "Windows", linux: "Linux", ios: "iPhone", web: "Browser", android: "Android" };
export const platformName = (platform: string) => platforms[platform] ?? "Unknown";
export const sessionName = ({ name, platform }: { name: string; platform: string }) => name.trim() || platforms[platform] || "Unknown device";
/** What runs there: the app with its version, a browser, or a terminal. */
export const sessionPlace = ({ commandLine, platform, version }: Session) =>
  commandLine ? "Command line" : version ? `${platforms[platform] ?? "Misty"} app ${version}` : platforms[platform];

export const longDate = (at: number) => new Date(at).toLocaleDateString(undefined, { year: "numeric", month: "long", day: "numeric" });

export const showingNames: Record<Showing, string> = { online: "Online", dnd: "Do not disturb", invisible: "Invisible" };
