import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ListRow,
  PaneLoading,
} from "@misty-ui/desktop";
import { who } from "@misty/work/tasks/taskActivity";
import type { TaskText } from "@misty/work/tasks/taskTypes";
import { timeFormat } from "./TaskComments";
import { TaskPersonFace, type TaskPeople } from "./TaskFace";
import { TaskTextEditor } from "./TaskTextEditor";
import type { KnownTask } from "./taskEditorExtensions";
import { tasksAPI } from "./tasksApi";

/** What a task's description said before, each with who changed it, to read and to bring back. */
export function TaskTextHistory({
  spaceId,
  taskId,
  people,
  knownTasks,
  onOpenTask,
  onRestore,
  onClose,
}: {
  spaceId: string;
  taskId: string;
  people: TaskPeople;
  knownTasks(): Map<string, KnownTask>;
  onOpenTask(task: KnownTask): void;
  onRestore(description: string): void;
  onClose(): void;
}) {
  const [texts, setTexts] = useState<TaskText[]>();
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [pickedId, setPickedId] = useState<number>();
  useEffect(() => {
    let current = true;
    void tasksAPI.descriptions(spaceId, taskId).then(
      ({ descriptions }) => {
        if (current) setTexts(descriptions);
      },
      () => {
        if (current) setFailed(true);
      },
    );
    return () => {
      current = false;
    };
  }, [spaceId, taskId, attempt]);
  const picked = texts?.find((text) => text.id === pickedId) ?? texts?.[0];
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent size="lg">
        <DialogHeader>
          <DialogTitle>Earlier descriptions</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          {!texts ? (
            <PaneLoading
              label="Loading earlier descriptions"
              error={failed ? "The earlier descriptions couldn't load." : undefined}
              onRetry={() => {
                setFailed(false);
                setAttempt((count) => count + 1);
              }}
            />
          ) : picked ? (
            <>
              <div className="misty-scrollbar-rounded max-h-40 shrink-0 overflow-y-auto">
                {texts.map((text) => (
                  <ListRow
                    key={text.id}
                    leading={
                      <TaskPersonFace userId={text.actor_user_id} people={people} size="glyph" />
                    }
                    label={`Before ${who(people, text.actor_user_id)} changed it`}
                    description={timeFormat.format(new Date(text.created_at))}
                    selected={text.id === picked.id}
                    onOpen={() => setPickedId(text.id)}
                  />
                ))}
              </div>
              <div className="misty-scrollbar-rounded max-h-96 min-h-14 overflow-y-auto">
                {picked.description.trim() ? (
                  <TaskTextEditor
                    key={picked.id}
                    spaceId={spaceId}
                    markdown={picked.description}
                    editable={false}
                    size="task"
                    label="Earlier description"
                    knownTasks={knownTasks}
                    onOpenTask={onOpenTask}
                    onChange={() => undefined}
                  />
                ) : (
                  <EmptyState title="It was empty" />
                )}
              </div>
            </>
          ) : (
            <EmptyState title="No earlier descriptions" />
          )}
        </DialogBody>
        {picked ? (
          <DialogFooter>
            <Button
              variant="primary"
              onClick={() => {
                onRestore(picked.description);
                onClose();
              }}
            >
              Restore
            </Button>
          </DialogFooter>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
