import { createPort } from "@/shared/lib/seams";
import { setHostTransport, type HostTransport } from "@misty/work/host/host_requests";
import { openHostStream, sendHostRequest } from "./remote_control";

export * from "@misty/work/host/host_requests";

export const relayHostTransport: HostTransport = {
  request: (hostId, op, args = {}) => sendHostRequest(hostId, op, args),
  stream: (hostId, op, args, handlers) => openHostStream(hostId, op, args, handlers),
};

export const hostTransportPort = createPort<HostTransport>("host-transport");

setHostTransport(() => hostTransportPort.maybe() ?? relayHostTransport);
