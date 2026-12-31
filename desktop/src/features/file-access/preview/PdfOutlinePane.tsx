import { Pressable, Text } from "@misty-ui/desktop";
import type { PdfOutlineItem } from "./pdfOutline";

export function PdfOutlinePane({
  outline,
  onOpenPage,
}: {
  outline: readonly PdfOutlineItem[];
  onOpenPage: (pageNumber: number) => void;
}) {
  return (
    <aside className="flex w-60 shrink-0 flex-col border-r border-[var(--workbench-divider)] bg-pane p-2">
      <Text size="caption" weight="medium" tone="muted" className="px-2 py-1">
        Outline
      </Text>
      <div className="misty-scrollbar-stable flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto">
        {outline.length === 0 ? (
          <Text size="caption" tone="muted" className="px-2 py-2">
            This PDF has no outline.
          </Text>
        ) : (
          outline.map((item, idx) => (
            <Pressable
              key={`${item.title}-${idx}`}
              className="flex w-full items-center justify-between rounded-[var(--radius-sm)] px-2 py-1 text-left hover:bg-row-hover"
              style={{ paddingLeft: `${8 + Math.min(item.depth, 4) * 12}px` }}
              onClick={() => {
                if (item.pageNumber) onOpenPage(item.pageNumber);
              }}
            >
              <Text size="caption" className="min-w-0">
                {item.title}
              </Text>
              {item.pageNumber ? (
                <Text size="caption" tone="muted" className="ml-2 shrink-0 tabular-nums">
                  {item.pageNumber}
                </Text>
              ) : null}
            </Pressable>
          ))
        )}
      </div>
    </aside>
  );
}
