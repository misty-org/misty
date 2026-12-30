import { useNavigate } from "react-router-dom";
import { FramedPage } from "@misty/ui";
import { hubRoute } from "@/shared/lib/hub_route";
import { DeviceAgents } from "./DeviceAgents";
import { DeviceExtensions } from "./DeviceExtensions";
import { DevicePicker } from "./DevicePicker";
import { HubAgents } from "./HubAgents";
import { HubBar } from "./HubBar";
import { HubDevices } from "./HubDevices";
import { HubExtensions } from "./HubExtensions";
import { HubServer } from "./HubServer";
import { HubSettings } from "./HubSettings";
import { useHubDevices } from "./hub_device";
import { hubPlace, type ExtensionView } from "./hub_parts";

/** Everything the person's work runs on and with: extensions, agents, devices, storage, Git, the server and how it all does. */
export function HubPage({ scope: _scope, route }: { scope: string; route: string }) {
  const navigate = useNavigate();
  const devices = useHubDevices();
  const { part, view, at, row } = hubPlace(route);
  const { picked } = devices;
  const go = (to: string) => void navigate(to);
  const onView = (tab: ExtensionView) => go(hubRoute("extensions", { tab }));
  return (
    <FramedPage
      toolbar={
        <HubBar part={part} onPart={(next) => go(hubRoute(next))}>
          {part === "extensions" || part === "agents" ? <DevicePicker {...devices} /> : null}
        </HubBar>
      }
    >
      {part === "devices" ? (
        <HubDevices at={at} />
      ) : part === "server" ? (
        <HubServer at={at} />
      ) : part === "storage" || part === "git" || part === "health" ? (
        <HubSettings key={part} area={part} at={at} row={row} />
      ) : part === "agents" ? (
        picked ? (
          <DeviceAgents key={picked.id} device={picked} />
        ) : (
          <HubAgents at={at} row={row} />
        )
      ) : picked ? (
        <DeviceExtensions key={picked.id} device={picked} view={view} onView={onView} />
      ) : (
        <HubExtensions view={view} onView={onView} />
      )}
    </FramedPage>
  );
}
