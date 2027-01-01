import type { CallSound } from "@misty/live/calls/callHome";
import { RowGroup, SectionHeading, SwitchRow } from "@misty-ui/mobile";
import { View } from "react-native";
import { callSoundNames, useCallSounds } from "@/features/spaces/calls/callSounds";

/** The sounds of a call, each on or off. */
export function CallSoundRows() {
  const { off, setOn } = useCallSounds();
  return (
    <View>
      <SectionHeading title="Call sounds" />
      <RowGroup>
        {(Object.keys(callSoundNames) as CallSound[]).map((sound) => (
          <SwitchRow
            key={sound}
            label={callSoundNames[sound]}
            on={!off.includes(sound)}
            onChange={(on) => setOn(sound, on)}
          />
        ))}
      </RowGroup>
    </View>
  );
}
