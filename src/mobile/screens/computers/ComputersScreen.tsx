import { RefreshCw, Star } from "lucide-react";
import { useEffect, useState } from "react";
import {
  Badge,
  Button,
  ComputerRow,
  EmptyState,
  IconButton,
  LargeTitleHeader,
  PaneLoading,
  PropertyList,
  PullToRefresh,
  StackPage,
  Text,
  notify,
  useStack,
} from "@misty/ui";
import {
  computerDevicesOf,
  installRemoteControlRealtime,
  sendHostRequest,
  useRemoteDevicesStore,
  type HostStatusResult,
} from "@/features/account";
import { errorText } from "@/shared/lib/format";
import { MobilePageWrapper } from "@/shared/platform/MobileSurface";

function ComputerDetailScreen({ deviceId }: { deviceId: string }) {
  const device = useRemoteDevicesStore((state) =>
    state.devices.find((item) => item.id === deviceId),
  );
  const makeMain = useRemoteDevicesStore((state) => state.makeMain);
  const [status, setStatus] = useState<HostStatusResult | null>(null);
  const [checking, setChecking] = useState(false);
  const [promoting, setPromoting] = useState(false);

  const inspect = async () => {
    if (!device?.online || !device.remote_control) return;
    setChecking(true);
    try {
      const result = await sendHostRequest<HostStatusResult>(device.id, "status.get", {});
      setStatus(result);
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    } finally {
      setChecking(false);
    }
  };

  useEffect(() => {
    if (device?.online && device.remote_control) void inspect();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [device?.id, device?.online, device?.remote_control]);

  if (!device) {
    return (
      <StackPage>
        <MobilePageWrapper title="Computer">
          <EmptyState title="Computer is no longer signed in" />
        </MobilePageWrapper>
      </StackPage>
    );
  }

  return (
    <StackPage>
      <MobilePageWrapper
        title={device.name || "Computer"}
        end={device.is_main ? <Badge>Main</Badge> : undefined}
      >
        <div className="flex flex-col gap-4 px-3 pt-2 pb-8">
          <PropertyList
            layout="grouped"
            items={[
              { label: "Platform", value: device.platform },
              {
                label: "Status",
                value: !device.remote_control
                  ? "Remote control off"
                  : device.online
                    ? "Online"
                    : "Asleep",
              },
              ...(status
                ? [
                    { label: "Running agents", value: String(status.running) },
                    { label: "Waiting approvals", value: String(status.waiting) },
                    { label: "Open terminals", value: String(status.terminals) },
                    { label: "Available engines", value: String(status.engines) },
                  ]
                : []),
            ]}
          />

          <div className="flex flex-col gap-2">
            {device.online && device.remote_control ? (
              <Button
                variant="secondary"
                icon={RefreshCw}
                disabled={checking}
                onClick={() => void inspect()}
              >
                Refresh live status
              </Button>
            ) : null}

            {!device.is_main ? (
              <Button
                variant="primary"
                icon={Star}
                disabled={promoting}
                onClick={() => {
                  setPromoting(true);
                  void makeMain(device.id)
                    .then(() =>
                      notify({ message: `${device.name || "Computer"} is now your main computer` }),
                    )
                    .catch((reason) => notify({ message: errorText(reason), tone: "error" }))
                    .finally(() => setPromoting(false));
                }}
              >
                Make main computer
              </Button>
            ) : null}
          </div>
        </div>
      </MobilePageWrapper>
    </StackPage>
  );
}

export function ComputersScreen() {
  const stack = useStack();
  const devices = useRemoteDevicesStore((state) => state.devices);
  const loaded = useRemoteDevicesStore((state) => state.loaded);
  const error = useRemoteDevicesStore((state) => state.error);
  const load = useRemoteDevicesStore((state) => state.load);

  useEffect(() => {
    installRemoteControlRealtime();
    void load();
  }, [load]);

  const computers = computerDevicesOf(devices);

  return (
    <StackPage className="flex flex-col">
      <LargeTitleHeader
        title="Computers"
        actions={
          <IconButton label="Refresh computers" onClick={() => void load()}>
            <RefreshCw />
          </IconButton>
        }
      />
      <PullToRefresh onRefresh={() => void load()} className="min-h-0 flex-1 px-3 pb-4">
        {!loaded ? (
          <PaneLoading
            label="Loading computers"
            what="your computers"
            error={error || null}
            onRetry={() => void load()}
          />
        ) : computers.length === 0 ? (
          <EmptyState title="No computers signed in" />
        ) : (
          <div className="flex flex-col gap-2">
            <Text size="meta" tone="muted" className="px-2 pt-1">
              Your computers
            </Text>
            {computers.map((computer) => {
              const platform = computer.platform.toLowerCase().includes("win") ? "windows" : "mac";
              const line = [
                computer.is_main ? "Main" : null,
                !computer.remote_control
                  ? "Remote control off"
                  : computer.online
                    ? "Online"
                    : "Asleep",
              ]
                .filter(Boolean)
                .join(", ");
              return (
                <ComputerRow
                  key={computer.id}
                  platform={platform}
                  name={computer.name || "Computer"}
                  line={line}
                  asleep={!computer.online}
                  onOpen={() =>
                    stack?.push({
                      key: `computer:${computer.id}`,
                      title: computer.name || "Computer",
                      render: () => <ComputerDetailScreen deviceId={computer.id} />,
                    })
                  }
                />
              );
            })}
          </div>
        )}
      </PullToRefresh>
    </StackPage>
  );
}
