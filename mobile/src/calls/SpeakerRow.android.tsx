import { ChoiceRow } from "@misty/ui-native";
import { Bluetooth, Headphones, Smartphone, Volume2 } from "lucide-react-native";
import { useEffect, useState } from "react";
import { create } from "zustand";
import { engine, type Speaker } from "./engine";

const rows = {
  speaker: { label: "Speaker", icon: Volume2 },
  earpiece: { label: "This phone", icon: Smartphone },
  headset: { label: "Headphones", icon: Headphones },
  bluetooth: { label: "Bluetooth", icon: Bluetooth },
} satisfies Record<Speaker, object>;

/** What the person chose. Until they do, Android picks, and doesn’t say which. */
const useChosen = create<{ speaker?: Speaker }>(() => ({}));

/** Where a call is heard. Android has no list of its own for this. */
export function SpeakerRow(_: { onClose: () => void }) {
  const [speakers, setSpeakers] = useState<Speaker[]>([]);
  const chosen = useChosen((state) => state.speaker);
  useEffect(() => void engine.speakers().then(setSpeakers, () => undefined), []);
  return speakers.map((speaker) => (
    <ChoiceRow
      key={speaker}
      {...rows[speaker]}
      selected={speaker === chosen}
      onPress={() => {
        engine.hearOn(speaker);
        useChosen.setState({ speaker });
      }}
    />
  ));
}
