import { Laptop } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
} from "@misty-ui/desktop";
import type { UnifiedDevice } from "@/features/account";
import type { HubDevices } from "./hubDevice";

const nameOf = (device: UnifiedDevice) => (device.isCurrent ? "This computer" : device.name);

/** Which computer's extensions or agents are shown. With only one there is nothing to choose. */
export function DevicePicker({ computers, picked, pick }: HubDevices) {
  const here = computers.find((device) => device.isCurrent);
  if (computers.length < 2) return null;
  return (
    <DropdownMenu>
      <MenuTrigger icon={Laptop} label="Device" value={picked ? picked.name : "This computer"} />
      <DropdownMenuContent align="end">
        <MenuRadioGroup value={picked?.id ?? here?.id ?? ""} onValueChange={pick}>
          {computers.map((device) => (
            <MenuRadioItem
              key={device.id}
              value={device.id}
              label={nameOf(device)}
              state={device.hostOnline ? undefined : "Offline"}
            />
          ))}
        </MenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
