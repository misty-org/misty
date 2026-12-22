import { useState } from "react";
import { CalendarClock } from "lucide-react";
import { EmptyState } from "@misty/ui";
import { WorkbenchAutomationsPage } from "@/features/spaces";

type Page = Parameters<typeof WorkbenchAutomationsPage>[0];

/** A workspace's own automations, in its Toolkit. */
export function WorkspaceAutomations({
  workspace,
  spaceId,
  onEditingChange,
}: {
  workspace: NonNullable<Page["workspace"]>;
  /** The Space its agents and schedules belong to. */
  spaceId?: string;
  onEditingChange?(editing: boolean): void;
}) {
  const [mode, setMode] = useState<NonNullable<Page["mode"]>>("schedules");
  if (!spaceId)
    return <EmptyState icon={CalendarClock} title="Join a Space to set up automations" />;
  return (
    <WorkbenchAutomationsPage
      key={spaceId}
      spaceId={spaceId}
      workspace={workspace}
      mode={mode}
      onModeChange={setMode}
      onEditingChange={onEditingChange}
    />
  );
}
