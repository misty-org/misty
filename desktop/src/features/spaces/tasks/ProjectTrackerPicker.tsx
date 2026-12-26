import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  type TrackerState,
} from "@misty/ui";
import { WorkbenchTrackerInbox } from "./WorkbenchTrackerInbox";
import type { SpaceTeam } from "@misty/work/tasks/task_types";
import type { LocalTrackerTarget } from "@misty/work/git/tracker_pages";

// The normal team view keeps detailed records and comment drafts. The
// picker pages through summaries, then returns just the selected identity.
export function ProjectTrackerPicker({
  team,
  source,
  filter,
  disabled,
  onPick,
}: {
  team: SpaceTeam;
  source: "issues" | "prs";
  filter: TrackerState;
  disabled: boolean;
  onPick(target: LocalTrackerTarget): void;
}) {
  const [open, setOpen] = useState(false);
  const label = source === "issues" ? "Browse all issues" : "Browse all pull requests";
  return (
    <div className="flex shrink-0 justify-center p-2">
      <Button size="sm" variant="quiet" disabled={disabled} onClick={() => setOpen(true)}>
        {label}
      </Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent size="lg" layout="scroll" placement="top">
          <DialogHeader>
            <DialogTitle>{label + " in " + team.name}</DialogTitle>
          </DialogHeader>
          <DialogBody>
            {open && (
              <WorkbenchTrackerInbox
                spaceId={team.space_id}
                source={source}
                teams={[team]}
                refresh={0}
                initialFilter={filter}
                onTeam={() => setOpen(false)}
                onPick={(target) => {
                  if (target.projectId !== team.id) return;
                  setOpen(false);
                  onPick(target);
                }}
              />
            )}
          </DialogBody>
        </DialogContent>
      </Dialog>
    </div>
  );
}
