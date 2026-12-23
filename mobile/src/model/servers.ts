/** Misty's own server. Someone who runs their own enters its address instead. */
export const mistyCloud = "Misty Cloud";

const cloudApi = __DEV__ ? "https://dev-api.mistysys.com/v1" : "https://api.mistysys.com/v1";

/** Where a server's API is. */
export const apiOf = (server: string) => (server === mistyCloud ? cloudApi : `${server}/v1`);

/** A server as people read it. */
export const serverName = (server: string) => server.replace(/^https?:\/\//, "");
