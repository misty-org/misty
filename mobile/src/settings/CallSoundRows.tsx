import type { CallSound } from "@misty/work/calls/call_home";
import { RowGroup, SectionHeading, SwitchRow } from "@misty/ui-native";
import { View } from "react-native";
import { callSoundNames, useCallSounds } from "@/calls/call_sounds";

/** The sounds of a call, each on or off. */
export function CallSoundRows() {
  const { off, setOn } = useCallSounds();
  return (
    <View>
      <SectionHeading title="Call sounds" />
      <RowGroup>
        {(Object.keys(callSoundNames) as CallSound[]).map((sound) => (
          <SwitchRow key={sound} label={callSoundNames[sound]} on={!off.includes(sound)} onChange={(on) => setOn(sound, on)} />
        ))}
      </RowGroup>
    </View>
  );
}
