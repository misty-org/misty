import type { CallControls } from "@misty/live/calls/callTypes";
import { BottomSheet, GroupRow, RowGroup, SwitchRow, afterSheet } from "@misty-ui/mobile";
import { ScreenShare, ScreenShareOff, SwitchCamera } from "lucide-react-native";
import { View } from "react-native";
import { useNoiseReduction } from "@/state/callStore";
import { canShareScreen } from "../../../../modules/calls";
import { engine } from "./engine";
import { shareScreen } from "./shareScreen";
import { SpeakerRow } from "./SpeakerRow";

/** How the person's own sound, camera and screen work in a call. */
export function CallSoundSheet({
  open,
  onClose,
  controls,
}: {
  open: boolean;
  onClose: () => void;
  controls?: CallControls | null;
}) {
  const sharing = Boolean(controls?.screenOn);
  const noise = useNoiseReduction((state) => state.value);
  return (
    <BottomSheet open={open} onClose={onClose} title="Sound, camera and screen">
      <View className="pb-1">
        <RowGroup>
          <SpeakerRow onClose={onClose} />
          {controls?.cameraOn ? (
            <GroupRow acts label="Switch camera" icon={SwitchCamera} onPress={engine.flipCamera} />
          ) : null}
          {controls && canShareScreen ? (
            <GroupRow
              acts
              label={sharing ? "Stop sharing your screen" : "Share your screen"}
              line={
                sharing
                  ? "Everyone in the call can see it"
                  : "Everyone in the call sees all of it, also other apps and notifications"
              }
              icon={sharing ? ScreenShareOff : ScreenShare}
              onPress={() => {
                onClose();
                afterSheet(() => void shareScreen());
              }}
            />
          ) : null}
          <SwitchRow
            label="Noise reduction"
            line="Filters background noise from your microphone"
            on={noise}
            onChange={(on) =>
              controls ? controls.setNoiseReduction(on) : useNoiseReduction.getState().set(on)
            }
          />
        </RowGroup>
      </View>
    </BottomSheet>
  );
}
