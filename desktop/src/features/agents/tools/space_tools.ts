import type { LocalToolHandler } from "./host";
import { itemTools } from "./space/items";
import { spaceAdminTools } from "./space/manage";
import { memberTools } from "./space/members";
import { messageTools } from "./space/messages";
import { searchTools } from "./space/search";
import { threadTools } from "./space/threads";
import { mediaTools } from "./space/media";
import { projectTools } from "./space/projects";
import { taskTools } from "./space/tasks";
import { teamTools } from "./space/teams";

export const spaceTools: Record<string, LocalToolHandler> = {
  ...messageTools,
  ...threadTools,
  ...itemTools,
  ...spaceAdminTools,
  ...memberTools,
  ...searchTools,
  ...mediaTools,
  ...teamTools,
  ...projectTools,
  ...taskTools,
};
