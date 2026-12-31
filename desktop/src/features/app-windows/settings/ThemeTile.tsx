import { Badge, cn, Pressable, Text } from "@misty-ui/desktop";
import type { NamedThemeDefinition } from "@/features/settings/appTheme";

/** A theme in the library: its name, its mode and its main colors. */
export function ThemeTile({
  theme,
  selected,
  onPick,
}: {
  theme: NamedThemeDefinition;
  selected: boolean;
  onPick(): void;
}) {
  return (
    <Pressable
      wash={selected ? undefined : "row"}
      onClick={onPick}
      className={cn(
        "flex flex-col gap-1.5 rounded-[var(--radius-md)] border p-2.5 transition",
        selected ? "border-tone-blue bg-tone-blue/10" : "border-[var(--workbench-divider)]",
      )}
    >
      <div className="flex items-center justify-between gap-1">
        <Text size="caption" weight="medium">
          {theme.name}
        </Text>
        <Badge>{theme.mode}</Badge>
      </div>
      <div className="flex items-center gap-1">
        {[
          theme.colors.canvas || (theme.mode === "light" ? "#f9fafb" : "#111214"),
          theme.colors.surface || (theme.mode === "light" ? "#f1f5f9" : "#1a1b1e"),
          theme.colors.accent || "#3b82f6",
          theme.colors.foreground || (theme.mode === "light" ? "#111827" : "#f4f4f5"),
        ].map((hex, i) => (
          <span
            key={i}
            className="h-3.5 w-5 rounded-xs border border-black/15"
            style={{ backgroundColor: hex }}
          />
        ))}
      </div>
    </Pressable>
  );
}
