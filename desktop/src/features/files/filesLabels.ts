import { shortcutSearchTerms } from "@features/settings/shortcuts";
import { desktopOs } from "@shared/platform/desktopOs";

/** The keys of a command as a menu shows them, with the person's own changes; empty for none. */
const of = (id: string) => shortcutSearchTerms(`files.${id}`)[2] ?? "";
const mac = desktopOs() === "macos";

/** Read as a menu opens, so a change in Settings shows at once. */
export const filesLabels = {
  get open() {
    return mac ? of("open") : "Enter";
  },
  quickLook: "Space",
  get info() {
    return of("info");
  },
  get rename() {
    return mac ? "Return" : of("rename");
  },
  get duplicate() {
    return of("duplicate");
  },
  get copy() {
    return of("copy");
  },
  get cut() {
    return of("cut");
  },
  get paste() {
    return of("paste");
  },
  get copyPath() {
    return of("copy_path");
  },
  get reveal() {
    return of("reveal");
  },
  get trash() {
    return of("trash");
  },
  get deleteNow() {
    return of("delete_now");
  },
  get newFolder() {
    return of("new_folder");
  },
  get goToFolder() {
    return of("go_to_folder");
  },
  get undo() {
    return of("undo");
  },
  get redo() {
    return of("redo");
  },
  get back() {
    return of("back");
  },
  get forward() {
    return of("forward");
  },
  get up() {
    return of("up");
  },
  get twoPanes() {
    return of("two_panes");
  },
  get copyToOther() {
    return of("copy_to_other");
  },
  get moveToOther() {
    return of("move_to_other");
  },
  get search() {
    return of("search");
  },
};
