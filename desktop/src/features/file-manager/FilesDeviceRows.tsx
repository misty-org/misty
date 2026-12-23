import { useCallback, useEffect, useState } from "react";
import { Button, ErrorState, notify, PaneLoading } from "@misty/ui";
import { disk, fileEvents, onFilesEvent, type DeviceAnswer } from "@/features/files";
import { DesktopSettingsRow as SettingsRow } from "@/features/settings";
import { messageOf } from "./format";

type Devices =
  | { status: "loading" }
  | { status: "failed"; message: string }
  | { status: "ready"; answers: DeviceAnswer[] };

/** What the person said about each of their other devices that asked for this computer's files. */
export function FilesDeviceRows({ working }: { working: boolean }) {
  const [devices, setDevices] = useState<Devices>({ status: "loading" });
  const [changing, setChanging] = useState(false);
  const load = useCallback(
    () =>
      disk.devices().then(
        (answers) => setDevices({ status: "ready", answers }),
        (cause) =>
          setDevices({
            status: "failed",
            message: messageOf(cause, "Your other devices couldn't be listed."),
          }),
      ),
    [],
  );
  useEffect(() => {
    void load();
    return onFilesEvent(fileEvents.devices, () => void load());
  }, [load]);

  const change = async (work: () => Promise<unknown>) => {
    setChanging(true);
    try {
      await work();
      await load();
    } catch (cause) {
      notify({ message: messageOf(cause, "That couldn't be changed. Try again."), tone: "error" });
    } finally {
      setChanging(false);
    }
  };

  if (devices.status === "loading") return <PaneLoading label="Your other devices" inline />;
  if (devices.status === "failed")
    return (
      <ErrorState
        inline
        title="Your other devices couldn't be listed"
        line={devices.message}
        action={{ label: "Try again", variant: "secondary", onClick: () => void load() }}
      />
    );
  const disabled = working || changing;
  return (
    <>
      <SettingsRow
        label="Your other devices"
        description={
          devices.answers.length
            ? "Only this computer decides which of them may open its files."
            : "None has asked yet. The first time one opens this computer's files, Misty asks you here."
        }
      >
        {null}
      </SettingsRow>
      {devices.answers.map(({ device, name, allowed }) => (
        <SettingsRow
          key={device}
          indent
          label={name}
          description={
            allowed
              ? "Can open and change files on this computer."
              : "Can't open files on this computer."
          }
        >
          <Button
            aria-label={allowed ? `Don't allow ${name}` : `Allow ${name}`}
            disabled={disabled}
            onClick={() =>
              void change(() => (allowed ? disk.refuseDevice(device) : disk.allowDevice(device)))
            }
          >
            {allowed ? "Don't allow" : "Allow"}
          </Button>
          <Button
            aria-label={`Remove ${name}`}
            disabled={disabled}
            onClick={() => void change(() => disk.forgetDevice(device))}
          >
            Remove
          </Button>
        </SettingsRow>
      ))}
    </>
  );
}
