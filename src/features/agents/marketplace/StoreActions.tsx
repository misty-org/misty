import { Button, ProgressPill } from "@misty/ui";
import type { BarAction } from "./explore_view";

export const actionLabels = ["Get", "Update", "Open"];

export function ActionButton({
  action,
  size = "sm",
  label,
}: {
  action: BarAction | null;
  size?: "sm" | "md";
  label?: string;
}) {
  if (!action) return null;
  if (action.progress)
    return (
      <ProgressPill
        value={action.progress.value}
        label={label ? `Downloading ${label}` : "Downloading"}
        size={size}
        widthOf={actionLabels}
      />
    );
  return (
    <Button
      variant={action.variant}
      size={size}
      disabled={action.disabled}
      widthOf={actionLabels}
      onClick={(event) => {
        event.stopPropagation();
        action.onClick();
      }}
    >
      {action.label}
    </Button>
  );
}
