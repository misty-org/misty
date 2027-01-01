import { useState, type ReactNode } from "react";
import { useNavigate } from "react-router-dom";
import { Bug } from "lucide-react";
import { Button, FramedPage, type FramedPageColumn } from "@misty-ui/desktop";
import { hubRoute, type HubPart } from "@shared/lib/hubRoute";
import { openReportProblemDialog } from "@features/agents/engine-config/performance/ReportProblemDialog";
import type { DeviceSection } from "@shared/lib/devicesDialog";
import { DeviceAgents } from "./DeviceAgents";
import { DeviceExtensions } from "./DeviceExtensions";
import { DevicePicker } from "./DevicePicker";
import { HubAgents } from "./HubAgents";
import { HubHeader } from "./HubColumn";
import { HubDevices } from "./HubDevices";
import { HubExtensions } from "./HubExtensions";
import { HubPermits } from "./HubPermits";
import { HubServer } from "./HubServer";
import { HubSettings } from "./HubSettings";
import { HubSidebar } from "./HubSidebar";
import { useHubDevices } from "./hubDevice";
import { hubPlace, type ExtensionView } from "./hubParts";

const partTitles: Record<HubPart, string> = {
  extensions: "Extensions",
  agents: "Agents",
  permits: "Permits",
  devices: "Devices",
  storage: "Storage",
  git: "Git",
  server: "Server",
  health: "Health",
};

/** Everything the person's work runs on and with: extensions, agents and their permits, devices, storage, Git, the server and how it all does. */
export function HubPage({ scope: _scope, route }: { scope: string; route: string }) {
  const navigate = useNavigate();
  const devices = useHubDevices();
  const { part, view, at, row } = hubPlace(route);
  const { picked } = devices;
  const [inspector, setInspector] = useState<FramedPageColumn | null>(null);
  const go = (to: string) => void navigate(to);
  const onView = (tab: ExtensionView) => go(hubRoute("extensions", { tab }));

  const deviceControl =
    part === "extensions" || part === "agents" ? <DevicePicker {...devices} /> : null;

  let body: ReactNode;
  if (part === "extensions") {
    body = picked ? (
      <DeviceExtensions
        key={picked.id}
        device={picked}
        view={view}
        onView={onView}
        devicePicker={deviceControl}
        onInspectorChange={setInspector}
      />
    ) : (
      <HubExtensions
        view={view}
        onView={onView}
        devicePicker={deviceControl}
        onInspectorChange={setInspector}
      />
    );
  } else if (part === "agents") {
    body = (
      <>
        <HubHeader title={partTitles.agents}>{deviceControl}</HubHeader>
        {picked ? (
          <DeviceAgents key={picked.id} device={picked} />
        ) : (
          <HubAgents at={at} row={row} />
        )}
      </>
    );
  } else if (part === "permits") {
    body = (
      <>
        <HubHeader title={partTitles.permits} />
        <HubPermits at={at} row={row} />
      </>
    );
  } else if (part === "devices") {
    const deviceAt =
      at === "connections" || at === "access" || at === "mobile-pairing" || at === "device-hub"
        ? (at as DeviceSection)
        : undefined;
    body = (
      <>
        <HubHeader title={partTitles.devices} />
        <HubDevices at={deviceAt} />
      </>
    );
  } else if (part === "server") {
    body = (
      <>
        <HubHeader title={partTitles.server} />
        <HubServer at={at === "server" ? "server" : undefined} />
      </>
    );
  } else if (part === "health") {
    body = (
      <>
        <HubHeader title={partTitles.health}>
          <Button variant="secondary" icon={Bug} onClick={openReportProblemDialog}>
            Report a problem
          </Button>
        </HubHeader>
        <HubSettings key={part} area={part} at={at} row={row} wide />
      </>
    );
  } else {
    body = (
      <>
        <HubHeader title={partTitles[part]} />
        <HubSettings key={part} area={part} at={at} row={row} />
      </>
    );
  }

  return (
    <FramedPage
      autoSaveId="hub"
      workMinWidth={320}
      start={{
        id: "hub-nav",
        label: "Resize Hub navigation",
        width: 212,
        minWidth: 180,
        maxWidth: 260,
        keep: true,
        content: <HubSidebar part={part} onPart={(next) => go(hubRoute(next))} />,
      }}
      end={part === "extensions" ? inspector : null}
    >
      {body}
    </FramedPage>
  );
}
