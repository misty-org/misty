import {
  matchesView,
  suggestedViewName,
  viewPreferences,
  withSavedView,
  type TrackerFilterValues,
  type TrackerPreferences,
  type TrackerState,
  type TrackerView,
} from "@misty-ui/shared/review";
import { ActionSheet, ConfirmSheet, IconButton, afterSheet } from "@misty-ui/mobile";
import { Bookmark, BookmarkCheck, Pencil, Plus, Save, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { newId } from "@/state/turnEvents";
import { NameSheet } from "@/app/shell/NameSheet";
import { phoneWord } from "@/app/shell/thisPhone";
import { saveViews, useInboxViews, type InboxSource } from "./inboxStore";

/** Filters kept by name: opening one, saving the ones that are set, and changing or deleting one. */
export function InboxViews({
  source,
  filters,
  state,
  onApply,
}: {
  source: InboxSource;
  filters: TrackerFilterValues;
  state: TrackerState;
  onApply: (preferences: TrackerPreferences) => void;
}) {
  const prs = source === "prs";
  const views = useInboxViews((kept) => kept[source]);
  const [chosen, setChosen] = useState<string>();
  const [sheet, setSheet] = useState<"menu" | "name" | "delete">();
  const [naming, setNaming] = useState<"new" | "update" | "rename">("new");
  const preferences = viewPreferences(filters, state);
  const selected =
    views.find((view) => view.id === chosen) ??
    views.find((view) => matchesView(view, preferences));
  const [held, setHeld] = useState<TrackerView>();
  const modified = selected && !matchesView(selected, preferences);
  const label = prs ? "Saved pull request views" : "Saved issue views";
  const close = () => setSheet(undefined);
  const next = (to: typeof sheet) =>
    afterSheet(() => {
      setHeld(selected);
      setSheet(to);
    });
  const name = (how: typeof naming) => {
    setNaming(how);
    next("name");
  };
  const save = async (called: string) => {
    const id = naming === "new" ? newId() : held?.id;
    if (!id) return;
    saveViews(source, (now) =>
      withSavedView(
        now,
        { id, name: called, preferences },
        naming === "new" ? undefined : { update: naming === "update" },
      ),
    );
    setChosen(id);
  };
  return (
    <>
      <IconButton
        label={label}
        icon={selected && !modified ? BookmarkCheck : Bookmark}
        onPress={() => setSheet("menu")}
      />
      <ActionSheet
        open={sheet === "menu"}
        onClose={close}
        label={label}
        rows={[
          ...views.map((view) => ({
            label: view.name,
            selected: view === selected && !modified,
            onPress: () => {
              setChosen(view.id);
              onApply(view.preferences);
            },
          })),
          { label: "Save current view", icon: Plus, onPress: () => name("new") },
          ...(selected && modified
            ? [{ label: `Update ${selected.name}`, icon: Save, onPress: () => name("update") }]
            : []),
          ...(selected
            ? [
                { label: "Rename view", icon: Pencil, onPress: () => name("rename") },
                { label: "Delete view", icon: Trash2, danger: true, onPress: () => next("delete") },
              ]
            : []),
        ]}
      />
      <NameSheet
        open={sheet === "name"}
        onClose={close}
        title={
          naming === "update"
            ? "Update filters"
            : naming === "rename"
              ? "Rename view"
              : "Save current view"
        }
        start={naming === "new" ? suggestedViewName(filters.involvement, prs) : held?.name}
        keeps={naming !== "rename"}
        confirm="Save"
        onConfirm={save}
      />
      <ConfirmSheet
        open={sheet === "delete"}
        onClose={close}
        title={`Delete “${held?.name ?? ""}”?`}
        body={`This removes the saved filters from this ${phoneWord}. Project items stay in place.`}
        confirm="Delete"
        danger
        onConfirm={() => {
          saveViews(source, (now) => now.filter((view) => view.id !== held?.id));
          setChosen(undefined);
        }}
      />
    </>
  );
}
