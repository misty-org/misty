import { reloadAppAsync } from "expo";
import { setKeeping } from "./account_folder";
import { saveSwitch, type SavedAccount } from "./account_saved";
import { keepOpenedLink } from "./opened_link";

/**
 * Starts Misty anew with another account, or with nobody's. Nothing that was read or is still on its way for the one
 * that was open outlives this, so none of it can show up in the other.
 */
export async function startAgainAs(next?: SavedAccount) {
  setKeeping(false);
  saveSwitch(next);
  keepOpenedLink();
  // What was kept a moment ago is still being written.
  await new Promise((resolve) => setTimeout(resolve, 300));
  await reloadAppAsync("Another account");
}
