import { X } from "lucide-react";
import { create } from "zustand";
import { FloatingPip, IconButton, Text, type PipCorner } from "@misty/ui";

export interface ThreadPreviewMiniItem {
  threadId: string;
  title: string;
  route: string;
  status?: string;
  previewText?: string;
}

const CORNER_KEY = "misty.preview-mini-player.corner.v1";

function readInitialCorner(): PipCorner {
  try {
    const raw = typeof localStorage !== "undefined" ? localStorage.getItem(CORNER_KEY) : null;
    if (
      raw === "top-left" ||
      raw === "top-right" ||
      raw === "bottom-left" ||
      raw === "bottom-right"
    ) {
      return raw;
    }
  } catch {
    // Ignore storage unavailability.
  }
  return "bottom-right";
}

interface MiniPlayerState {
  item: ThreadPreviewMiniItem | null;
  corner: PipCorner;
  show(item: ThreadPreviewMiniItem): void;
  dismiss(): void;
  setCorner(corner: PipCorner): void;
}

export const usePreviewMiniPlayer = create<MiniPlayerState>((set) => ({
  item: null,
  corner: readInitialCorner(),
  show: (item) => set({ item }),
  dismiss: () => set({ item: null }),
  setCorner: (corner) => {
    try {
      if (typeof localStorage !== "undefined") localStorage.setItem(CORNER_KEY, corner);
    } catch {
      // Ignore storage failures.
    }
    set({ corner });
  },
}));

export function ThreadPreviewMiniPlayer({
  onOpenRoute,
}: {
  onOpenRoute(route: string): void;
}) {
  const item = usePreviewMiniPlayer((state) => state.item);
  const corner = usePreviewMiniPlayer((state) => state.corner);
  const setCorner = usePreviewMiniPlayer((state) => state.setCorner);
  const dismiss = usePreviewMiniPlayer((state) => state.dismiss);

  if (!item) return null;

  const openAndClose = () => {
    const target = item.route;
    dismiss();
    onOpenRoute(target);
  };

  return (
    <FloatingPip
      label={`Thread preview: ${item.title}`}
      caption={item.title}
      status={item.status}
      corner={corner}
      onCornerChange={setCorner}
      onOpen={openAndClose}
      onDock={openAndClose}
      openLabel={`Open ${item.title}`}
      active={item.status === "Working"}
      actions={
        <IconButton size="sm" label="Dismiss preview" onClick={dismiss}>
          <X />
        </IconButton>
      }
      picture={
        <div className="flex size-full flex-col justify-between bg-[var(--surface-panel)] p-3 text-left">
          <Text size="meta" tone="muted" wrap>
            {item.previewText || "Live thread preview"}
          </Text>
        </div>
      }
    />
  );
}
