import { Combine, FolderInput, Palette, Pencil, Plus, TextCursorInput, Trash2 } from "lucide-react";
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
  RowGroupLabel,
  TagDot,
  notify,
  tagToneName,
  useConfirmDelete,
} from "@misty-ui/desktop";
import { tagToneNumbers } from "@misty-ui/shared/tasks";
import { tasksAPI } from "@/features/spaces/tasks/tasksApi";
import { shortNameLimit, type SpaceTask, type TaskLabel } from "@misty/work/tasks/taskTypes";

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

type LabelPart = "name" | "description" | "group";

/** What each part of a label is asked for with. */
const partWords: Record<LabelPart, { title: string; field: string }> = {
  name: { title: "Rename label", field: "Name" },
  description: { title: "Describe label", field: "Description" },
  group: { title: "New group", field: "Group name" },
};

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
  const [writing, setWriting] = useState<{ label: TaskLabel; part: LabelPart } | null>(null);
  const { confirm, dialog } = useConfirmDelete();
  const failed = (fallback: string) => (error: unknown) =>
    notify({ message: error instanceof Error ? error.message : fallback, tone: "error" });
  const used = (label: TaskLabel) =>
    tasks.filter((task) => task.label_ids.includes(label.id)).length;
  const groups = [...new Set(labels.map((label) => label.group ?? ""))].sort((a, b) =>
    a.localeCompare(b),
  );
  const named = groups.filter(Boolean);
  const change = (label: TaskLabel, input: Parameters<typeof tasksAPI.updateLabel>[2]) =>
    void tasksAPI
      .updateLabel(spaceId, label.id, input)
      .then(onChanged, failed("The label didn't change."));
  const row = (label: TaskLabel) => {
    const count = used(label);
    const others = labels.filter((other) => other.id !== label.id);
    return (
      <ListRow
        key={label.id}
        leading={<TagDot color={label.tone} label={label.name} />}
        label={label.name}
        description={
          label.description || (count === 1 ? "On 1 open task" : `On ${count} open tasks`)
        }
        onOpen={onOpen ? () => onOpen(label) : undefined}
        menu={
          <>
            <MenuItem
              icon={Pencil}
              label="Rename"
              onSelect={() => setWriting({ label, part: "name" })}
            />
            <MenuItem
              icon={TextCursorInput}
              label="Describe"
              onSelect={() => setWriting({ label, part: "description" })}
            />
            <MenuSubmenu icon={Palette} label="Color">
              <MenuRadioGroup
                value={String(label.tone)}
                onValueChange={(value) => change(label, { tone: Number(value) })}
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
            <MenuSubmenu icon={FolderInput} label="Group">
              <MenuRadioGroup
                value={label.group ?? ""}
                onValueChange={(group) => change(label, { group })}
              >
                <MenuRadioItem value="" label="No group" />
                {named.map((group) => (
                  <MenuRadioItem key={group} value={group} label={group} />
                ))}
              </MenuRadioGroup>
              <MenuItem
                icon={Plus}
                label="New group"
                onSelect={() => setWriting({ label, part: "group" })}
              />
            </MenuSubmenu>
            {others.length ? (
              <MenuSubmenu icon={Combine} label="Merge into">
                {others.map((other) => (
                  <MenuItem
                    key={other.id}
                    icon={<TagDot color={other.tone} label={other.name} />}
                    label={other.name}
                    onSelect={() =>
                      void confirm({
                        title: `Merge ${label.name} into ${other.name}?`,
                        what: `Its tasks get ${other.name} instead, and ${label.name} goes for good.`,
                        confirmLabel: "Merge",
                        onConfirm: async () => {
                          await tasksAPI.mergeLabel(spaceId, label.id, other.id);
                          onChanged();
                        },
                      })
                    }
                  />
                ))}
              </MenuSubmenu>
            ) : null}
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
  };
  return (
    <>
      <div className="flex flex-col gap-3 px-2 py-2">
        {labels.length ? (
          groups.map((group) => (
            <section key={group} aria-label={group || "Labels"}>
              {group ? <RowGroupLabel title={group} /> : null}
              {labels.filter((label) => (label.group ?? "") === group).map(row)}
            </section>
          ))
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
      {writing ? (
        <RenameItemDialog
          key={`${writing.label.id}:${writing.part}`}
          title={partWords[writing.part].title}
          fieldLabel={partWords[writing.part].field}
          initialName={writing.part === "group" ? "" : (writing.label[writing.part] ?? "")}
          optional={writing.part === "description"}
          onConfirm={async (words) => {
            await tasksAPI.updateLabel(spaceId, writing.label.id, { [writing.part]: words });
            onChanged();
          }}
          onClose={() => setWriting(null)}
        />
      ) : null}
      {dialog}
    </>
  );
}
