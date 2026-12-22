import { ProjectRepositoryViews } from "./ProjectRepositoryViews";
import { WorkbenchTrackerInbox } from "./WorkbenchTrackerInbox";
import {
  GlobalWorkbenchTasksPage,
  SingleSpaceWorkbenchTasksPage,
  type WorkbenchTasksProps,
} from "./TaskLists";

const trackers = { ProjectRepositoryViews, WorkbenchTrackerInbox };

export function WorkbenchTasksPage(props: WorkbenchTasksProps) {
  if (!props.spaceId) return <GlobalWorkbenchTasksPage {...props} trackers={trackers} />;
  return <SingleSpaceWorkbenchTasksPage {...props} trackers={trackers} />;
}
