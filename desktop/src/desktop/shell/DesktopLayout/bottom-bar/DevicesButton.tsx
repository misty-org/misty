import { Laptop } from "lucide-react";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  IconButton,
  ToolSuspense,
  lazyTool,
} from "@misty-ui/desktop";
import { useDevicesDialog } from "@/shared/lib/devicesDialog";

const HubDevices = lazyTool(() =>
  import("@/desktop/shell/DesktopLayout/hub/HubDevices").then((m) => ({
    default: m.HubDevices,
  })),
);

/** Opens Devices (computers, this computer, phone pairing, SSH servers, and simulators) from the bottom bar. */
export function DevicesButton() {
  const open = useDevicesDialog((state) => state.open);
  const section = useDevicesDialog((state) => state.section);
  const openDialog = useDevicesDialog((state) => state.openDialog);
  const close = useDevicesDialog((state) => state.close);

  return (
    <>
      <IconButton
        label="Devices"
        aria-pressed={open}
        onClick={() => (open ? close() : openDialog())}
      >
        <Laptop />
      </IconButton>
      <Dialog open={open} onOpenChange={(next) => (!next ? close() : openDialog(section))}>
        <DialogContent size="lg" layout="scroll">
          <DialogHeader>
            <DialogTitle>Devices</DialogTitle>
          </DialogHeader>
          <DialogBody>
            {open ? (
              <ToolSuspense label="Loading devices" what="devices">
                <HubDevices at={section} inDialog />
              </ToolSuspense>
            ) : null}
          </DialogBody>
        </DialogContent>
      </Dialog>
    </>
  );
}
