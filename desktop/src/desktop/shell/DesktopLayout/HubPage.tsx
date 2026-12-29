import { useNavigate } from "react-router-dom";
import { FramedPage } from "@misty/ui";
import { hubRoute } from "@/shared/lib/hub_route";
import { DeviceAgents } from "./hub/DeviceAgents";
import { DeviceExtensions } from "./hub/DeviceExtensions";
import { DevicePicker } from "./hub/DevicePicker";
import { HubAgents } from "./hub/HubAgents";
import { HubBar } from "./hub/HubBar";
import { HubDevices } from "./hub/HubDevices";
import { HubExtensions } from "./hub/HubExtensions";
import { HubServer } from "./hub/HubServer";
import { useHubDevices } from "./hub/hub_device";
import { hubPlace, type ExtensionView } from "./hub/hub_parts";

/** What every device of the person has: extensions, agents, the devices themselves and the server. */
export function HubPage({ scope: _scope, route }: { scope: string; route: string }) {
  const navigate = useNavigate();
  const devices = useHubDevices();
  const { part, view, at } = hubPlace(route);
  const { picked } = devices;
  const go = (to: string) => void navigate(to, { replace: true });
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
      ) : part === "agents" ? (
        picked ? (
          <DeviceAgents key={picked.id} device={picked} />
        ) : (
          <HubAgents at={at} />
        )
      ) : picked ? (
        <DeviceExtensions key={picked.id} device={picked} view={view} onView={onView} />
      ) : (
        <HubExtensions view={view} onView={onView} />
      )}
    </FramedPage>
  );
}
