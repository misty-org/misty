import { Pencil, Play, Plus, Square, Trash2 } from "lucide-react";
import { useState } from "react";
import {
  Button,
  DatePickerMenu,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  ListRow,
  MenuItem,
  Popover,
  PopoverContent,
  PopoverTrigger,
  SectionHeading,
  Text,
  dayLabel,
  dayString,
  notify,
  useNow,
} from "@misty/ui";
import { tasksAPI } from "./tasks_api";
import { PersonOrAgentFace, type TaskPeople } from "./TaskFace";
import { who } from "./TaskConversation";
import type { SpaceTask, TaskTimeEntry } from "./task_types";

export function durationWords(seconds: number) {
  const whole = Math.max(0, Math.round(seconds));
  if (whole < 60) return `${whole}s`;
  const minutes = Math.floor(whole / 60);
  if (minutes < 60) return `${minutes}m`;
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return rest ? `${hours}h ${rest}m` : `${hours}h`;
}

function seconds(entry: TaskTimeEntry, now: number) {
  const end = entry.ended_at ? new Date(entry.ended_at).getTime() : now;
  return (end - new Date(entry.started_at).getTime()) / 1000;
}

function parseDuration(raw: string) {
  const text = raw.trim().toLowerCase();
  const hours = text.match(/(\d+(?:\.\d+)?)\s*h/);
  const minutes = text.match(/(\d+)\s*m/);
  if (hours || minutes)
    return (hours ? Number(hours[1]) * 60 : 0) + (minutes ? Number(minutes[1]) : 0);
  const plain = Number(text);
  return Number.isFinite(plain) && plain > 0 ? plain : 0;
}

function TimeDialog({
  entry,
  onSave,
  onClose,
}: {
  entry?: TaskTimeEntry;
  onSave(startedAt: string, endedAt: string, note: string): Promise<unknown>;
  onClose(): void;
}) {
  const start = entry ? new Date(entry.started_at) : new Date();
  const [day, setDay] = useState(dayString(start));
  const [length, setLength] = useState(
    entry?.ended_at
      ? durationWords((new Date(entry.ended_at).getTime() - start.getTime()) / 1000)
      : "",
  );
  const [note, setNote] = useState(entry?.note ?? "");
  const [picking, setPicking] = useState(false);
  const [error, setError] = useState("");
  const minutes = parseDuration(length);
  const save = async () => {
    if (!minutes) {
      setError("Write how long, such as 1h 30m or 45m.");
      return;
    }
    const [year, month, date] = day.split("-").map(Number);
    const begin = new Date(year, month - 1, date, start.getHours(), start.getMinutes());
    const end = new Date(begin.getTime() + minutes * 60_000);
    try {
      await onSave(begin.toISOString(), end.toISOString(), note.trim());
      onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The time couldn't be saved.");
    }
  };
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{entry ? "Edit time" : "Log time"}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <div className="grid grid-cols-2 gap-3">
            <div className="flex flex-col gap-1.5">
              <Text size="meta" tone="muted">
                Day
              </Text>
              <Popover open={picking} onOpenChange={setPicking}>
                <PopoverTrigger asChild>
                  <Button variant="secondary" justify="start">
                    {dayLabel(day)}
                  </Button>
                </PopoverTrigger>
                <PopoverContent kind="flush" size="sm" align="start">
                  <DatePickerMenu
                    label="Day"
                    placeholder="Pick the day…"
                    value={day}
                    required
                    onChange={(next) => {
                      if (next) setDay(next);
                      setPicking(false);
                    }}
                  />
                </PopoverContent>
              </Popover>
            </div>
            <Field label="How long" error={error || undefined}>
              <Input
                autoFocus
                value={length}
                placeholder="1h 30m"
                onChange={(event) => setLength(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") void save();
                }}
              />
            </Field>
          </div>
          <Field label="Note">
            <Input value={note} maxLength={500} onChange={(event) => setNote(event.target.value)} />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" onClick={() => void save()}>
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function TaskTime({
  spaceId,
  task,
  entries,
  people,
  me,
  onChanged,
}: {
  spaceId: string;
  task: SpaceTask;
  entries: TaskTimeEntry[];
  people: TaskPeople;
  me: string;
  onChanged(): void;
}) {
  const [open, setOpen] = useState(false);
  const [editing, setEditing] = useState<TaskTimeEntry | "new" | null>(null);
  const running = entries.some((entry) => !entry.ended_at);
  const now = useNow(running ? "second" : "minute");
  const mine = entries.find((entry) => !entry.ended_at && entry.user_id === me);
  const total = entries.reduce((sum, entry) => sum + seconds(entry, now), 0);
  const failed = (fallback: string) => (error: unknown) =>
    notify({ message: error instanceof Error ? error.message : fallback, tone: "error" });
  const toggleTimer = () =>
    void (mine ? tasksAPI.stopTimer(spaceId, task.id) : tasksAPI.startTimer(spaceId, task.id)).then(
      onChanged,
      failed("The timer couldn't change."),
    );
  return (
    <section aria-label="Time tracking" className="flex flex-col" data-task-section="time">
      <div className="flex items-center gap-1">
        <div className="min-w-0 flex-1">
          <SectionHeading
            title={total ? `Time tracking, ${durationWords(total)}` : "Time tracking"}
            as="h3"
            open={open}
            onOpenChange={setOpen}
          />
        </div>
        <Button variant="quiet" size="sm" icon={mine ? Square : Play} onClick={toggleTimer}>
          {mine ? "Stop timer" : "Start timer"}
        </Button>
        <Button variant="quiet" size="sm" icon={Plus} onClick={() => setEditing("new")}>
          Log time
        </Button>
      </div>
      {open ? (
        entries.length ? (
          entries.map((entry) => (
            <ListRow
              key={entry.id}
              leading={<PersonOrAgentFace userId={entry.user_id} people={people} size="xs" />}
              label={entry.note || who(people, entry.user_id)}
              description={
                entry.note
                  ? who(people, entry.user_id)
                  : dayLabel(dayString(new Date(entry.started_at)))
              }
              trailing={
                <Text
                  size="meta"
                  tone={entry.ended_at ? "muted" : "default"}
                  className="tabular-nums"
                >
                  {entry.ended_at
                    ? durationWords(seconds(entry, now))
                    : `Running ${durationWords(seconds(entry, now))}`}
                </Text>
              }
              menu={
                entry.user_id === me || task.can_manage ? (
                  <>
                    <MenuItem icon={Pencil} label="Edit" onSelect={() => setEditing(entry)} />
                    <MenuItem
                      icon={Trash2}
                      label="Delete"
                      danger
                      onSelect={() =>
                        void tasksAPI
                          .deleteTime(spaceId, task.id, entry.id)
                          .then(onChanged, failed("The time couldn't be deleted."))
                      }
                    />
                  </>
                ) : undefined
              }
            />
          ))
        ) : (
          <Text size="meta" tone="muted" className="px-2 py-1.5">
            No time logged yet
          </Text>
        )
      ) : null}
      {editing ? (
        <TimeDialog
          entry={editing === "new" ? undefined : editing}
          onSave={(startedAt, endedAt, note) =>
            (editing === "new"
              ? tasksAPI.logTime(spaceId, task.id, startedAt, endedAt, note)
              : tasksAPI.editTime(spaceId, task.id, editing.id, {
                  started_at: startedAt,
                  ended_at: endedAt,
                  note,
                })
            ).then(onChanged)
          }
          onClose={() => setEditing(null)}
        />
      ) : null}
    </section>
  );
}
