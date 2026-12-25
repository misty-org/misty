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
  FramedBar,
  Input,
  ListRow,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSubmenu,
  OptionSelect,
  RenameItemDialog,
  TagDot,
  Text,
  notify,
  tagToneName,
  useConfirmDelete,
} from "@misty/ui";
import { tagToneNumbers } from "@misty/ui/tasks";
import { tasksAPI } from "./tasks_api";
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
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!name.trim()} onClick={() => void save()}>
            Create
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function LabelsPage({
  spaceId,
  labels,
  tasks,
  onChanged,
}: {
  spaceId: string;
  labels: TaskLabel[];
  tasks: SpaceTask[];
  onChanged(): void;
}) {
  const [making, setMaking] = useState(false);
  const [renaming, setRenaming] = useState<TaskLabel | null>(null);
  const { confirm, dialog } = useConfirmDelete();
  const failed = (fallback: string) => (error: unknown) =>
    notify({ message: error instanceof Error ? error.message : fallback, tone: "error" });
  const used = (label: TaskLabel) =>
    tasks.filter((task) => task.label_ids.includes(label.id)).length;
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <FramedBar
        start={
          <Text size="control" weight="semibold" tone="bright">
            Labels
          </Text>
        }
      >
        {labels.length ? (
          <Button variant="primary" onClick={() => setMaking(true)}>
            New label
          </Button>
        ) : null}
      </FramedBar>
      <div className="min-h-0 flex-1 overflow-y-auto px-2 py-2">
        {labels.length ? (
          labels.map((label) => {
            const count = used(label);
            return (
              <ListRow
                key={label.id}
                leading={<TagDot color={label.tone} label={label.name} />}
                label={label.name}
                description={count === 1 ? "On 1 open task" : `On ${count} open tasks`}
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
            line="Labels sort tasks across every project in this Space."
            action={{ label: "New label", onClick: () => setMaking(true) }}
          />
        )}
      </div>
      {making ? (
        <NewLabelDialog
          spaceId={spaceId}
          onClose={() => {
            setMaking(false);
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
    </div>
  );
}
