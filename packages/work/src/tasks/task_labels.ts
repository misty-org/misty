import type { SpaceTask, TaskLabel } from "./task_types";

/** One label to pick. Spaces can each have their own label of the same name, and they read as one. */
export interface LabelChoice {
  /** Its labels' IDs, which also is what a filter keeps. */
  value: string;
  ids: string[];
  name: string;
  tone: number;
}

export const labelChoiceIds = (value: string) => value.split(",");

export function labelChoices(labels: readonly TaskLabel[]): LabelChoice[] {
  const choices = new Map<string, LabelChoice>();
  for (const label of labels) {
    const name = label.name.trim().toLowerCase();
    const known = choices.get(name);
    const ids = [...(known?.ids ?? []), label.id];
    choices.set(name, {
      name: known?.name ?? label.name,
      tone: known?.tone ?? label.tone,
      ids,
      value: ids.join(","),
    });
  }
  return [...choices.values()];
}

/** The label a task is listed under, where each task is listed once. */
export const leadingLabel = (
  task: Pick<SpaceTask, "label_ids">,
  choices: readonly LabelChoice[],
): LabelChoice | undefined =>
  choices.find((choice) => choice.ids.some((id) => task.label_ids.includes(id)));
