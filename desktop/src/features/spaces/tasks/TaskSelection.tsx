import { Command, X } from "lucide-react";
import { Button, IconButton, Surface, Text, ToolbarDivider } from "@misty-ui/desktop";
import type { TasksPageState } from "./useTasksPageState";

/** What to do with the picked tasks, over the foot of their list. */
export function TaskSelection({ s, count }: { s: TasksPageState; count: number }) {
  if (!count) return null;
  return (
    <div className="pointer-events-none absolute inset-x-0 bottom-4 flex justify-center">
      <Surface
        role="toolbar"
        aria-label={`${count} selected`}
        tone="card"
        edge="hairline"
        radius="lg"
        raised
        className="pointer-events-auto flex items-center gap-1 p-1 pl-3"
      >
        <Text size="control" weight="medium" tone="bright" className="tabular-nums">
          {`${count} selected`}
        </Text>
        <ToolbarDivider />
        <Button variant="quiet" icon={Command} onClick={() => s.setCommanding("root")}>
          Actions
        </Button>
        <IconButton label="Clear" shortcut="Esc" onClick={() => s.setPicked([])}>
          <X />
        </IconButton>
      </Surface>
    </div>
  );
}
