import { createPort } from "@shared/lib/seams";
import { setHostTransport, type HostTransport } from "@misty/agent-kit/host/hostRequests";
import { openHostStream, sendHostRequest } from "./remoteControl";

export * from "@misty/agent-kit/host/hostRequests";

export const relayHostTransport: HostTransport = {
  request: (hostId, op, args = {}) => sendHostRequest(hostId, op, args),
  stream: (hostId, op, args, handlers) => openHostStream(hostId, op, args, handlers),
};

export const hostTransportPort = createPort<HostTransport>("host-transport");

setHostTransport(() => hostTransportPort.maybe() ?? relayHostTransport);
