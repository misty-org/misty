/** Misty's own server. Someone who runs their own enters its address instead. */
export const mistyCloud = "Misty Cloud";

const cloudApi = __DEV__ ? "https://dev-api.mistysys.com/v1" : "https://api.mistysys.com/v1";

/** Misty's own website, which has the plans of Misty Cloud. */
export const website = __DEV__ ? "http://localhost:5176" : "https://mistysys.com";

/** Where a server's API is. */
export const apiOf = (server: string) => (server === mistyCloud ? cloudApi : `${server}/v1`);

/** A server as people read it. */
export const serverName = (server: string) => server.replace(/^https?:\/\//, "");
