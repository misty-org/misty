import type { McpAppHostContext } from "@misty/agent-kit/mcp-apps";

export function hostTheme(): Pick<McpAppHostContext, "theme" | "styles"> {
  const root = document.documentElement;
  const style = getComputedStyle(root);
  const read = (name: string) => style.getPropertyValue(name).trim() || undefined;
  return {
    theme: root.dataset.themeMode === "light" ? "light" : "dark",
    styles: {
      variables: {
        "--color-background-primary": read("--misty-theme-bg"),
        "--color-background-secondary": read("--misty-theme-card"),
        "--color-text-primary": read("--misty-theme-text"),
        "--color-text-secondary": read("--misty-theme-text-muted"),
        "--color-text-danger": read("--misty-theme-danger"),
        "--color-border-primary": read("--misty-theme-border"),
        "--color-border-secondary": read("--misty-theme-border-strong"),
        "--font-sans": read("--font-sans"),
        "--font-mono": read("--font-mono"),
      },
    },
  };
}
