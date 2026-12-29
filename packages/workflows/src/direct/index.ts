import { googleActions } from "./google.ts";
import { microsoftActions } from "./microsoft.ts";
import { otherActions } from "./others.ts";
import type { Direct } from "./send.ts";
import { slackActions } from "./slack.ts";

export { Sender } from "./send.ts";

/** The actions the engine does by itself. The pack only has their names, fields and answers. */
export const direct: Record<string, Direct> = {
  ...slackActions,
  ...googleActions,
  ...microsoftActions,
  ...otherActions,
};
