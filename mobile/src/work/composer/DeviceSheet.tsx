import { listReachableDevices, type DevicePickerRequirements } from "@misty/work/devices/device_picker";
import { BottomSheet, OptionRow, Text } from "@misty/ui-native";
import { useMemo } from "react";
import { View } from "react-native";
import { useDeviceTrust } from "@/model/device_trust_store";

/** The computers that can be reached now. The ones that can't do the job say why, and none is ever picked by itself. */
export function DeviceSheet({
  open,
  onClose,
  title,
  note,
  selectedDeviceId,
  requirements,
  onSelect,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  /** What picking one does. */
  note?: string;
  selectedDeviceId?: string | null;
  requirements?: DevicePickerRequirements;
  onSelect: (deviceId: string) => void;
}) {
  const devices = useDeviceTrust((state) => state.devices);
  const reachable = useMemo(() => listReachableDevices(devices, requirements), [devices, requirements]);
  return (
    <BottomSheet open={open} onClose={onClose} title={title}>
      <View className="pb-3">
        {note ? <Text size="meta" tone="muted" className="px-4 pb-2">{note}</Text> : null}
        {reachable.length ? (
          reachable.map(({ device, eligible, unmetReasons }) => (
            <OptionRow
              key={device.device_id}
              label={device.name || device.device_id}
              line={eligible ? undefined : unmetReasons.join(", ")}
              detail={eligible ? "Reachable" : undefined}
              disabled={!eligible}
              selected={device.device_id === selectedDeviceId}
              onPress={() => {
                onClose();
                onSelect(device.device_id);
              }}
            />
          ))
        ) : (
          <Text size="meta" tone="muted" className="px-4 py-2">
            No computer can be reached right now. Open Misty on one with Remote Control on.
          </Text>
        )}
      </View>
    </BottomSheet>
  );
}
