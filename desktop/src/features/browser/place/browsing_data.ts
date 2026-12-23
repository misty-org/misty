import { invoke } from "@tauri-apps/api/core";
import { personStore } from "./browser_tabs";

export type BrowsingData = "history" | "downloads" | "cookies" | "cache";
export const allBrowsingData: BrowsingData[] = ["history", "downloads", "cookies", "cache"];

/** Clears the signed-in person's browsing data from this computer. Their files stay. */
export async function clearBrowsingData(kinds: BrowsingData[]): Promise<void> {
  const store = personStore();
  if (!store) throw new Error("Sign in to clear your browsing data.");
  await invoke("browser_data_clear", { store, kinds });
}
