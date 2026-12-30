import {
  ArrowDownUp,
  Camera,
  Compass,
  Eye,
  FileDown,
  FileText,
  Globe,
  Hourglass,
  MousePointerClick,
  Search,
  Wrench,
  X,
  type LucideIcon,
} from "lucide-react";
import type { BrowserLogRow } from "./browser_log_api";

const actions: Record<string, [verb: string, icon: LucideIcon]> = {
  open: ["Opened", Compass],
  search: ["Searched the web for", Globe],
  close: ["Closed the page", X],
  read: ["Read the page", FileText],
  snapshot: ["Read the page", Eye],
  find: ["Looked for", Search],
  visual: ["Looked at the page", Camera],
  scroll: ["Scrolled", ArrowDownUp],
  click: ["Clicked", MousePointerClick],
  wait: ["Waited for", Hourglass],
  pdf: ["Saved the page as a PDF", FileDown],
};

const bare = (operation: string) => operation.replace(/^browser\./, "");

export function siteOf(url: string): string {
  try {
    return new URL(url).host.replace(/^www\./, "");
  } catch {
    return url;
  }
}

export function actionIcon(row: BrowserLogRow): LucideIcon {
  return actions[bare(row.operation)]?.[1] ?? Wrench;
}

export function actionSentence(row: BrowserLogRow): string {
  const name = bare(row.operation);
  const verb = actions[name]?.[0] ?? name.replace(/_/g, " ").replace(/^./, (c) => c.toUpperCase());
  if (!row.target) return name === "wait" ? "Waited for the page" : verb;
  const target = name === "open" ? row.target.replace(/^https?:\/\/(www\.)?/, "") : row.target;
  return name === "find" || name === "search" || name === "wait"
    ? `${verb} “${target}”`
    : `${verb} ${target}`;
}

export function verdictWords(row: BrowserLogRow): string {
  switch (row.verdict) {
    case "navigated":
      return "went to a new page";
    case "changed":
      return "the page changed";
    case "unchanged":
      return "nothing changed";
    default:
      return "";
  }
}
