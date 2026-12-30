import { Palette, Pencil, Trash2 } from "lucide-react";
import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  Field,
  Input,
  ListRow,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSubmenu,
  OptionSelect,
  RenameItemDialog,
  TagDot,
  notify,
  tagToneName,
  useConfirmDelete,
} from "@misty/ui";
import { tagToneNumbers } from "@misty/ui/tasks";
import { tasksAPI } from "@/features/spaces/tasks/tasks_api";
import { shortNameLimit, type SpaceTask, type TaskLabel } from "@misty/work/tasks/task_types";

const tones = tagToneNumbers;

function NewLabelDialog({ spaceId, onClose }: { spaceId: string; onClose(): void }) {
  const [name, setName] = useState("");
  const [tone, setTone] = useState(4);
  const [error, setError] = useState("");
  const save = async () => {
    if (!name.trim()) return;
    try {
      await tasksAPI.createLabel(spaceId, name.trim(), tone);
      onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The label couldn't be made.");
    }
  };
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>New label</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <Field label="Name" error={error || undefined}>
            <Input
              autoFocus
              value={name}
              maxLength={shortNameLimit}
              onChange={(event) => setName(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void save();
              }}
            />
          </Field>
          <Field label="Color">
            <OptionSelect
              value={String(tone)}
              onValueChange={(value) => setTone(Number(value))}
              options={tones.map((value) => ({
                value: String(value),
                label: tagToneName(value),
                icon: <TagDot color={value} label={tagToneName(value)} />,
              }))}
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" disabled={!name.trim()} onClick={() => void save()}>
            Create
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** The labels a Space sorts its tasks with, each with what can be done to it. */
export function LabelsList({
  spaceId,
  labels,
  tasks,
  making,
  onMaking,
  onOpen,
  onChanged,
}: {
  spaceId: string;
  labels: TaskLabel[];
  tasks: SpaceTask[];
  /** Whether a label is being made, which the page around it starts. */
  making: boolean;
  onMaking(making: boolean): void;
  /** Lists the tasks with a label, where there is a list to show. */
  onOpen?(label: TaskLabel): void;
  onChanged(): void;
}) {
  const [renaming, setRenaming] = useState<TaskLabel | null>(null);
  const { confirm, dialog } = useConfirmDelete();
  const failed = (fallback: string) => (error: unknown) =>
    notify({ message: error instanceof Error ? error.message : fallback, tone: "error" });
  const used = (label: TaskLabel) =>
    tasks.filter((task) => task.label_ids.includes(label.id)).length;
  return (
    <>
      <div className="px-2 py-2">
        {labels.length ? (
          labels.map((label) => {
            const count = used(label);
            return (
              <ListRow
                key={label.id}
                leading={<TagDot color={label.tone} label={label.name} />}
                label={label.name}
                description={count === 1 ? "On 1 open task" : `On ${count} open tasks`}
                onOpen={onOpen ? () => onOpen(label) : undefined}
                menu={
                  <>
                    <MenuItem icon={Pencil} label="Rename" onSelect={() => setRenaming(label)} />
                    <MenuSubmenu icon={Palette} label="Color">
                      <MenuRadioGroup
                        value={String(label.tone)}
                        onValueChange={(value) =>
                          void tasksAPI
                            .updateLabel(spaceId, label.id, { tone: Number(value) })
                            .then(onChanged, failed("The color didn't change."))
                        }
                      >
                        {tones.map((value) => (
                          <MenuRadioItem
                            key={value}
                            value={String(value)}
                            icon={<TagDot color={value} label={tagToneName(value)} />}
                            label={tagToneName(value)}
                          />
                        ))}
                      </MenuRadioGroup>
                    </MenuSubmenu>
                    <MenuItem
                      icon={Trash2}
                      label="Delete"
                      danger
                      onSelect={() =>
                        void confirm({
                          title: `Delete ${label.name}?`,
                          what: "It comes off every task that has it.",
                          onConfirm: async () => {
                            await tasksAPI.deleteLabel(spaceId, label.id);
                            onChanged();
                          },
                        })
                      }
                    />
                  </>
                }
              />
            );
          })
        ) : (
          <EmptyState
            title="No labels yet"
            line="Labels sort tasks across every team in this Space."
            action={{ label: "New label", onClick: () => onMaking(true) }}
          />
        )}
      </div>
      {making ? (
        <NewLabelDialog
          spaceId={spaceId}
          onClose={() => {
            onMaking(false);
            onChanged();
          }}
        />
      ) : null}
      {renaming ? (
        <RenameItemDialog
          key={renaming.id}
          title="Rename label"
          fieldLabel="Name"
          initialName={renaming.name}
          onConfirm={async (name) => {
            await tasksAPI.updateLabel(spaceId, renaming.id, { name });
            onChanged();
          }}
          onClose={() => setRenaming(null)}
        />
      ) : null}
      {dialog}
    </>
  );
}
