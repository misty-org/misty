export type MobileSearchScope = "all" | "agents" | "settings" | "space" | "messages";

export interface ParsedMobileSearch {
  raw: string;
  typed: boolean;
  scope: MobileSearchScope;
  text: string;
}

const PREFIX_SCOPES: Record<string, Exclude<MobileSearchScope, "all">> = {
  "@": "agents",
  "/": "settings",
  "#": "space",
  "!": "messages",
};

export function parseMobileSearch(raw: string): ParsedMobileSearch {
  const trimmed = raw.trimStart();
  if (!trimmed) return { raw, typed: false, scope: "all", text: "" };
  const scope = PREFIX_SCOPES[trimmed[0]];
  if (scope) {
    return {
      raw,
      typed: true,
      scope,
      text: trimmed.slice(1).trim(),
    };
  }
  return {
    raw,
    typed: true,
    scope: "all",
    text: trimmed.trim(),
  };
}
