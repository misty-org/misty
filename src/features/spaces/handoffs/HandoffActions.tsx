import { useState } from "react";
import { Button } from "@misty/ui";
import { WorkDraftDialog } from "@/features/spaces/tasks/WorkDraftDialog";
import { workDraftPort } from "@/shared/lib/work_draft_port";
import { markHandoffHandled } from "./handled_handoffs";

export function HandoffActions(props: {
  spaceId: string;
  me: string;
  handoffId: string;
  text: string;
}) {
  const [open, setOpen] = useState(false);
  const done = () => markHandoffHandled(props.me, props.spaceId, props.handoffId);
  return (
    <div className="flex min-w-0 items-center gap-2">
      {workDraftPort.maybe() && (
        <Button type="button" variant="secondary" onClick={() => setOpen(true)}>
          Open in Work
        </Button>
      )}
      <Button type="button" variant="quiet" onClick={done}>
        Dismiss
      </Button>
      {open && (
        <WorkDraftDialog
          title="Open handoff in Work"
          spaceId={props.spaceId}
          prompt={props.text}
          onOpened={done}
          onClose={() => setOpen(false)}
        />
      )}
    </div>
  );
}
