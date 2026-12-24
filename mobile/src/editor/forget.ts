import { forgetReads } from "@/git/project_reads";
import { forgetEditor } from "./documents";
import { forgetTabs } from "./open_tabs";
import { forgetSearches } from "./SearchArea";

/** Nothing of a person's projects stays on this phone once they sign out or their account goes. */
export function forgetProjects() {
  forgetEditor();
  forgetReads();
  forgetTabs();
  forgetSearches();
}
