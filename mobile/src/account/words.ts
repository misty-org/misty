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

const platforms: Record<Session["platform"], string> = { macos: "Mac", windows: "Windows PC", linux: "Linux computer", ios: "iPhone", web: "Browser", android: "Android phone" };
export const sessionName = (session: Session) => session.name.trim() || platforms[session.platform];

export const longDate = (at: number) => new Date(at).toLocaleDateString(undefined, { year: "numeric", month: "long", day: "numeric" });

export const showingNames: Record<Showing, string> = { online: "Online", dnd: "Do not disturb", invisible: "Invisible" };
