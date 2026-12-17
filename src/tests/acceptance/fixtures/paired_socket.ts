// Node's WebSocket needs its own Event constructor. Keep it out of jsdom's
// DOM event realm and pass original frame text to the renderer unchanged.
import { parentPort, workerData } from "node:worker_threads";

const channel = parentPort;
if (!channel || !/^http:\/\/127\.0\.0\.1:\d+$/.test(workerData.api))
  throw new Error("Expected a loopback test worker");
const url = new URL("/realtime", workerData.api);
url.protocol = "ws:";
url.searchParams.set("live", "1");
url.searchParams.set("ticket", workerData.ticket);
const connection = new WebSocket(url);
connection.onmessage = (event) => channel.postMessage(event.data);
connection.onerror = () => {
  throw new Error("Paired viewer socket failed");
};
channel.on("message", (payload: string) => connection.send(payload));
