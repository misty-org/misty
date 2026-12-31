import { useState, type ReactNode } from "react";
import { Plus } from "lucide-react";
import { Button } from "@misty-ui/desktop";
import { LabelsList } from "@/features/spaces/code-review/LabelsList";
import { TasksHeader } from "@/features/spaces/tasks/TasksHeader";
import type { TaskPageActions } from "@/features/spaces/tasks/useTaskPageActions";
import type { TasksPageState } from "@/features/spaces/tasks/useTasksPageState";
import { PlaceColumn, PlaceFrame } from "./PlaceFrame";

/** The Space's labels, which every team's tasks share. */
export function LabelsPage({
  s,
  a,
  lead,
}: {
  s: TasksPageState;
  a: TaskPageActions;
  lead?: ReactNode;
}) {
  const [making, setMaking] = useState(false);
  return (
    <PlaceFrame
      label="Labels"
      toolbar={[
        <TasksHeader key="header" s={s} lead={lead}>
          <Button variant="primary" icon={Plus} onClick={() => setMaking(true)}>
            New label
          </Button>
        </TasksHeader>,
      ]}
    >
      <PlaceColumn>
        <LabelsList
          spaceId={s.place}
          labels={s.data.labels}
          tasks={s.data.tasks}
          making={making}
          onMaking={setMaking}
          onOpen={(label) => a.narrowTo("labels", label.id)}
          onChanged={s.data.reloadLabels}
        />
      </PlaceColumn>
    </PlaceFrame>
  );
}
