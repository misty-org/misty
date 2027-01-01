/** What the app loads from Build only when it is needed, so none of it is part of startup. */
export const loadAgentReviews = () => import("./workspaces/files/agentReviews");
