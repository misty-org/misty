import { FileCode2 } from "lucide-react";
import { useState } from "react";
import { Button } from "@misty-ui/desktop";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { DeviceEnvironmentDialog } from "./DeviceEnvironmentDialog";
import { RemoteAccessRows } from "./RemoteAccessRows";

/** Who may control this computer, and what its agents find on it. */
export function ThisComputerSection() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <RemoteAccessRows />
      <Row
        label="Environment"
        description="Edit ~/.misty/environment.toml and inspect installed agent CLIs."
      >
        <Button variant="secondary" icon={FileCode2} onClick={() => setOpen(true)}>
          Configure
        </Button>
      </Row>
      <DeviceEnvironmentDialog
        key={open ? "local" : ""}
        hostId={open ? "local" : null}
        name="This computer"
        onClose={() => setOpen(false)}
      />
    </>
  );
}
