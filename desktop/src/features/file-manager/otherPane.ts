import { notify } from "@misty-ui/desktop";
import { canDropIn } from "./transfers/fileDrag";
import { spotOf, type FileItem } from "./model";
import { sourceOf } from "./sources";
import { openTabOf, otherSide, type TabsStore } from "./store/tabsStore";

/** Whether the folder in the other pane can take these. */
export function otherPaneTakes(tabs: TabsStore, items: FileItem[], copy: boolean): boolean {
  const state = tabs.getState();
  const other = otherSide(state);
  if (!other || !items.length || items.some((item) => sourceOf(item).inTrash)) return false;
  return (copy || items.every(spotOf)) && canDropIn(openTabOf(other).place, items, false);
}

export function sendToOther(tabs: TabsStore, items: FileItem[], copy: boolean) {
  const other = otherSide(tabs.getState());
  if (!other) return;
  if (!otherPaneTakes(tabs, items, copy)) {
    notify({
      message: `These can't be ${copy ? "copied" : "moved"} to the other pane. Open a different folder there first.`,
    });
    return;
  }
  const { pane, place } = openTabOf(other);
  pane.actions.dropInto(place, items, copy, "move");
}
