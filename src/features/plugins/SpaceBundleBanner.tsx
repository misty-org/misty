import { useState } from "react";
import { Button, Surface, Text } from "@misty/ui";
import type { SpaceBundleItem } from "./api/space_bundles";
import type { Installation } from "./library";

export function SpaceBundleBanner({
  spaceId,
  items,
  installed,
  busy,
  onReview,
}: {
  spaceId: string | null;
  items: readonly SpaceBundleItem[];
  installed: readonly Installation[];
  busy: boolean;
  onReview: (item: SpaceBundleItem) => void;
}) {
  const [dismissed, setDismissed] = useState<Record<string, boolean>>({});

  if (!spaceId || items.length === 0) return null;

  const installedIds = new Set(
    installed.flatMap((row) => [row.release.manifest.id, row.release.key]),
  );
  const pending = items.filter(
    (item) =>
      !installedIds.has(item.id) &&
      !installedIds.has(`catalog.${item.id}`) &&
      !dismissed[`${spaceId}:${item.source}:${item.id}`],
  );
  if (pending.length === 0) return null;

  return (
    <div className="mx-auto w-full max-w-6xl px-5 pt-4">
      <Surface className="flex flex-col gap-3 p-4">
        <div className="flex items-center justify-between gap-2">
          <div className="flex flex-col gap-0.5">
            <Text size="body" weight="semibold" tone="bright">
              Space recommended extensions ({pending.length})
            </Text>
            <Text size="meta" tone="muted" wrap>
              Review each pinned extension locally before installing. Nothing is installed
              automatically.
            </Text>
          </div>
          <Button
            variant="quiet"
            size="sm"
            onClick={() => {
              const next: Record<string, boolean> = { ...dismissed };
              for (const item of pending) {
                next[`${spaceId}:${item.source}:${item.id}`] = true;
              }
              setDismissed(next);
            }}
          >
            Dismiss
          </Button>
        </div>
        <div className="flex flex-col gap-2">
          {pending.map((item) => (
            <div
              key={`${item.source}:${item.id}`}
              className="flex items-center justify-between gap-2 border-t pt-2"
            >
              <div className="flex min-w-0 flex-col">
                <Text size="body" weight="medium">
                  {item.id} ({item.version})
                </Text>
                <Text size="meta" tone="muted" wrap>
                  {item.reason || `Pinned ${item.source} release`}
                </Text>
              </div>
              <Button size="sm" disabled={busy} onClick={() => onReview(item)}>
                Review
              </Button>
            </div>
          ))}
        </div>
      </Surface>
    </div>
  );
}
