import type { DevicePickerRequirements } from "@misty/work/devices/device_picker";
import { Icon, PropertyChip } from "@misty/ui-native";
import { Monitor } from "lucide-react-native";
import { useState } from "react";
import { useDeviceTrust } from "@/model/device_trust_store";
import { DeviceSheet } from "./DeviceSheet";

/** Which computer the next message runs on. */
export function DevicePickerChip({
  selectedDeviceId,
  onSelect,
  requirements,
  label = "Device",
}: {
  selectedDeviceId: string | null;
  onSelect: (deviceId: string) => void;
  requirements?: DevicePickerRequirements;
  label?: string;
}) {
  const [open, setOpen] = useState(false);
  const name = useDeviceTrust((state) => state.devices.find((item) => item.device_id === selectedDeviceId)?.name);
  return (
    <>
      <PropertyChip
        mark={<Icon icon={Monitor} size="detail" color="cream-muted" />}
        label={label}
        value={name || selectedDeviceId || "Choose device"}
        empty={!selectedDeviceId}
        onPress={() => setOpen(true)}
      />
      <DeviceSheet
        open={open}
        onClose={() => setOpen(false)}
        title="Choose a computer"
        selectedDeviceId={selectedDeviceId}
        requirements={requirements}
        onSelect={onSelect}
      />
    </>
  );
}
