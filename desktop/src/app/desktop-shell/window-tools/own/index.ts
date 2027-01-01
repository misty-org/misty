import { buildTools } from "./buildTools";
import { chatTools } from "./chatTools";
import { fileTools } from "./fileTools";
import { issueTools } from "./issueTools";
import { workflowTools } from "./workflowTools";

/** What agents do with the parts of Misty beside chats and code. They load with the first call of one. */
export const ownTools = {
  ...workflowTools,
  ...fileTools,
  ...chatTools,
  ...issueTools,
  ...buildTools,
};
