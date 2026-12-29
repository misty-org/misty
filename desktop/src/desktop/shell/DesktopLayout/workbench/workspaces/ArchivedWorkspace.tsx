import { createContext, useContext } from "react";
import { Button, Surface, Text } from "@misty/ui";

/** Set while a workspace is put away: what it says, and what brings it back. */
export const ArchivedWorkspace = createContext<{ line: string; restore(): void } | null>(null);

/** Stands where a message is written, in a workspace that can only be read. */
export function ArchivedWorkspaceBar() {
  const archived = useContext(ArchivedWorkspace);
  if (!archived) return null;
  return (
    <Surface
      tone="card"
      edge="hairline"
      radius="lg"
      className="flex items-center justify-between gap-3 px-3 py-2"
    >
      <Text size="control" tone="muted" wrap>
        {archived.line}
      </Text>
      <Button variant="secondary" onClick={archived.restore}>
        Restore
      </Button>
    </Surface>
  );
}
