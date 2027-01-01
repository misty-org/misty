import { X } from "lucide-react";
import { IconButton, SettingsRow, Text } from "@misty-ui/desktop";

/** Things a card lists, each with a way to take it away. A Bot asks for more by itself. */
export function Reach({
  label,
  items,
  none,
  onRemove,
}: {
  label: string;
  items: { id: string; name: string }[];
  none: string;
  onRemove(id: string): void;
}) {
  return (
    <SettingsRow label={label} stacked={items.length > 0}>
      {items.length ? (
        <div className="flex flex-col">
          {items.map((item) => (
            <div key={item.id} className="flex h-8 items-center justify-between gap-2">
              <Text size="meta" className="min-w-0 flex-1">
                {item.name}
              </Text>
              <IconButton size="sm" label={`Remove ${item.name}`} onClick={() => onRemove(item.id)}>
                <X />
              </IconButton>
            </div>
          ))}
        </div>
      ) : (
        <Text size="meta" tone="muted">
          {none}
        </Text>
      )}
    </SettingsRow>
  );
}
