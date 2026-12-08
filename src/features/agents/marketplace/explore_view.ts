export const explorePages = ["apps", "mine"] as const;
export type ExplorePage = (typeof explorePages)[number];

const aliases: Record<string, ExplorePage> = {
  all: "apps",
  updates: "mine",
  installed: "mine",
};

export function pageOf(tab: string | null): ExplorePage {
  if (!tab) return "apps";
  if ((explorePages as readonly string[]).includes(tab)) return tab as ExplorePage;
  return aliases[tab] ?? "apps";
}

export interface BarAction {
  label: string;
  variant: "get" | "secondary";
  disabled?: boolean;
  progress?: { value?: number };
  onClick: () => void;
}
