import { Button, ListRow, RowGroupSection } from "@misty/ui";
import type { StrayAutomation } from "./automation_owners";

/** Automations that no open workspace shows, so none keeps running out of sight. */
export function StrayAutomations({
  items,
  disabled,
  onAdd,
}: {
  items: readonly StrayAutomation[];
  disabled: boolean;
  onAdd(id: string): void;
}) {
  if (!items.length) return null;
  return (
    <RowGroupSection title="Not in a workspace">
      {items.map((item) => (
        <ListRow
          key={item.id}
          label={item.name}
          description={item.from ? `From ${item.from}` : undefined}
          trailing={
            <Button size="sm" disabled={disabled} onClick={() => onAdd(item.id)}>
              Add here
            </Button>
          }
        />
      ))}
    </RowGroupSection>
  );
}
