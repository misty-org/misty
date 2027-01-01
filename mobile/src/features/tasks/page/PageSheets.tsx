import {
  addView,
  isBuiltInView,
  layOutView,
  layoutNames,
  renameView,
  type TaskLayout,
} from "@misty/core/tasks/taskDisplay";
import { ActionSheet, afterSheet, ConfirmSheet, Field } from "@misty-ui/mobile";
import {
  ChartGantt,
  CopyPlus,
  Kanban,
  List,
  Pencil,
  Trash2,
  type LucideIcon,
} from "lucide-react-native";
import { useState } from "react";
import { useTasks, useTaskView } from "@/state/taskStore";

export const layoutIcons: Record<TaskLayout, LucideIcon> = {
  list: List,
  board: Kanban,
  timeline: ChartGantt,
};

/** What can be done with a view. The ones every list has keep their names and stay. */
export function ViewMenu({
  viewId,
  onClose,
}: {
  /** Nothing is open while it is undefined. */ viewId?: string;
  onClose: () => void;
}) {
  const { views } = useTaskView();
  const [about, setAbout] = useState(viewId);
  if (viewId && viewId !== about) setAbout(viewId);
  const view = views.find((item) => item.id === about);
  const [doing, setDoing] = useState<"rename" | "delete">();
  const [name, setName] = useState("");
  const { changeViews, copyView, dropView } = useTasks.getState();
  if (!view) return null;
  const own = !isBuiltInView(view.id);
  return (
    <>
      <ActionSheet
        open={Boolean(viewId)}
        onClose={onClose}
        label={view.name}
        rows={[
          ...(own
            ? [
                {
                  label: "Rename",
                  icon: Pencil,
                  onPress: () => {
                    setName(view.name);
                    afterSheet(() => setDoing("rename"));
                  },
                },
              ]
            : []),
          { label: "Duplicate", icon: CopyPlus, onPress: () => copyView(view.id) },
          ...(own
            ? [
                {
                  label: "Delete",
                  icon: Trash2,
                  danger: true,
                  onPress: () => afterSheet(() => setDoing("delete")),
                },
              ]
            : []),
        ]}
      />
      <ConfirmSheet
        open={doing === "rename"}
        onClose={() => setDoing(undefined)}
        title="Rename view"
        confirm="Rename"
        disabled={!name.trim()}
        onConfirm={() => changeViews((now) => renameView(now, view.id, name))}
      >
        {(submit) => (
          <Field
            autoFocus
            selectTextOnFocus
            label="Name"
            value={name}
            onChangeText={setName}
            maxLength={80}
            returnKeyType="done"
            onSubmitEditing={submit}
          />
        )}
      </ConfirmSheet>
      <ConfirmSheet
        open={doing === "delete"}
        onClose={() => setDoing(undefined)}
        title={`Delete “${view.name}”?`}
        body="Its layout and filters go. The tasks in it stay."
        confirm="Delete"
        danger
        onConfirm={() => dropView(view.id)}
      />
    </>
  );
}

/** Makes a view, starting from how it lays tasks out. */
export function NewViewSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  return (
    <ActionSheet
      open={open}
      onClose={onClose}
      label="New view"
      rows={(Object.keys(layoutNames) as TaskLayout[]).map((layout) => ({
        label: layoutNames[layout],
        icon: layoutIcons[layout],
        onPress: () => useTasks.getState().changeViews((now) => addView(now, layout)),
      }))}
    />
  );
}

export const layOut = (layout: TaskLayout) =>
  useTasks.getState().changeViews((now) => layOutView(now, layout));
