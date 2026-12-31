import type { ReactNode } from "react";
import { Check, Plus, Trash2 } from "lucide-react";
import { Button, IconButton, Input, Text } from "@misty-ui/desktop";
import type { PreviewComment, PreviewComments } from "./usePreviewComments";

/** The comments beside a previewed document, with the box to add one. */
export function PreviewCommentsPane<T extends PreviewComment>({
  comments,
  empty,
  placeholder,
  badge,
  onAdd,
}: {
  comments: PreviewComments<T>;
  empty: string;
  placeholder: string;
  /** Where in the document a comment belongs. */
  badge: (item: T) => ReactNode;
  onAdd: () => void;
}) {
  return (
    <aside className="flex w-72 shrink-0 flex-col border-l border-[var(--workbench-divider)] bg-pane p-3">
      <Text size="meta" weight="medium" className="mb-2">
        Comments ({comments.items.length})
      </Text>
      <div className="misty-scrollbar-stable flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto">
        {comments.items.length === 0 ? (
          <Text size="caption" tone="muted">
            {empty}
          </Text>
        ) : (
          comments.items.map((item) => (
            <div
              key={item.id}
              className="flex flex-col gap-1 rounded-[var(--radius-sm)] border-[length:var(--hairline)] border-[var(--workbench-divider)] p-2"
            >
              <div className="flex items-center justify-between gap-1">
                {badge(item)}
                <div className="flex items-center gap-0.5">
                  <IconButton
                    label={item.resolved ? "Reopen comment" : "Resolve comment"}
                    onClick={() => comments.toggle(item.id)}
                  >
                    <Check />
                  </IconButton>
                  <IconButton label="Delete comment" onClick={() => comments.remove(item.id)}>
                    <Trash2 />
                  </IconButton>
                </div>
              </div>
              <Text
                size="caption"
                wrap
                className={item.resolved ? "line-through opacity-60" : undefined}
              >
                {item.body}
              </Text>
            </div>
          ))
        )}
      </div>
      <div className="mt-2 flex items-center gap-1.5 border-t border-[var(--workbench-divider)] pt-2">
        <Input
          value={comments.draft}
          placeholder={placeholder}
          onChange={(e) => comments.setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              onAdd();
            }
          }}
        />
        <Button variant="secondary" size="sm" icon={Plus} onClick={onAdd}>
          Add
        </Button>
      </div>
    </aside>
  );
}
