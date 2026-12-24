import { listReachableDevices } from "@misty/work/devices/device_picker";
import { OptionRow, Text } from "@misty/ui-native";
import { View } from "react-native";
import { useDeviceTrust } from "@/model/device_trust_store";

const platforms = ["macos", "windows", "linux"];

/** Every confirmed computer an automation can belong to. One that is asleep can be picked: the work waits for it. */
export function ComputerChoices({ provider, value, onPick }: { provider: string; value: string; onPick: (deviceId: string) => void }) {
  const devices = useDeviceTrust((state) => state.devices);
  const computers = devices.filter((device) => platforms.includes(device.platform) && device.confirmed_at !== null && device.revoked_at === null);
  const reachable = new Map(listReachableDevices(devices, { provider }).map((option) => [option.device.device_id, option]));
  if (!computers.length) return <Text size="meta" tone="muted" className="px-4 py-1">You have no confirmed computer yet. Open Misty on one and sign in.</Text>;
  return (
    <View accessibilityRole="radiogroup" accessibilityLabel="Computer">
      {computers.map((device) => {
        const option = reachable.get(device.device_id);
        return (
          <OptionRow
            key={device.device_id}
            label={device.name || device.device_id}
            line={option ? option.unmetReasons.join(", ") || undefined : "Can't be reached right now. Runs wait until it can."}
            selected={device.device_id === value}
            onPress={() => onPick(device.device_id)}
          />
        );
      })}
    </View>
  );
}
