import { refreshWatchedCachedResources } from "@/api/cache/cached_resource";

export const alwaysGrantsKey = (channel: string) => `agents/always-grants:${channel}`;

export const reloadAlwaysGrants = () => refreshWatchedCachedResources("agents/always-grants:");
