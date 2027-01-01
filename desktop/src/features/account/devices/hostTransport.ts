import { setHostTransport, type HostTransport } from "@misty/agent-kit/host/hostRequests";
import { openHostStream, sendHostRequest } from "./remoteControl";

export * from "@misty/agent-kit/host/hostRequests";

const transport: HostTransport = { request: sendHostRequest, stream: openHostStream };

setHostTransport(() => transport);
