import type { CallControls } from "@misty/work/calls/call_types";
import { BottomSheet, GroupRow, RowGroup, SwitchRow, afterSheet } from "@misty/ui-native";
import { SwitchCamera, Volume2 } from "lucide-react-native";
import { View } from "react-native";
import { useNoiseReduction } from "@/model/call_store";
import { engine } from "./engine";

/** How the person's own sound and camera work in a call. */
export function CallSoundSheet({ open, onClose, controls }: { open: boolean; onClose: () => void; controls?: CallControls | null }) {
  const noise = useNoiseReduction((state) => state.value);
  return (
    <BottomSheet open={open} onClose={onClose} title="Sound and camera">
      <View className="pb-1">
        <RowGroup>
          <GroupRow
            acts
            label="Speaker"
            line="This phone, headphones or another speaker"
            icon={Volume2}
            onPress={() => {
              onClose();
              afterSheet(engine.pickSpeaker);
            }}
          />
          {controls?.cameraOn ? <GroupRow acts label="Switch camera" icon={SwitchCamera} onPress={engine.flipCamera} /> : null}
          <SwitchRow
            label="Noise reduction"
            line="Filters background noise from your microphone"
            on={noise}
            onChange={(on) => (controls ? controls.setNoiseReduction(on) : useNoiseReduction.getState().set(on))}
          />
        </RowGroup>
      </View>
    </BottomSheet>
  );
}
