import type { CallControls, CallPerson } from "@misty/work/calls/callTypes";
import { volumeLevels } from "@misty/work/calls/callWords";
import { spaceCan } from "@misty/work/spaces/spaceRights";
import { ActionSheet, type ActionRow } from "@misty-ui/mobile";
import {
  Hand,
  Maximize2,
  MicOff,
  Minimize2,
  UserMinus,
  Volume2,
  VolumeX,
} from "lucide-react-native";
import { useState } from "react";
import { usePhoneCall } from "@/model/callStore";
import { useSpace } from "@/model/spaceStore";

/** What the person can do about someone in the call. How loud they are is for this phone only. */
export function CallPersonSheet({
  person,
  name,
  spaceId,
  controls,
  pinned,
  me,
  onClose,
}: {
  person?: CallPerson;
  name: (person: CallPerson) => string;
  spaceId: string;
  controls: CallControls;
  pinned: string | null;
  me: string;
  onClose: () => void;
}) {
  const space = useSpace(spaceId)?.space;
  const [shown, setShown] = useState(person);
  if (person && person !== shown) setShown(person);
  if (!shown) return null;
  const { id } = shown;
  const inFront = pinned === id;
  const rows: ActionRow[] = [
    {
      label: inFront ? "Show everyone" : "Focus",
      icon: inFront ? Minimize2 : Maximize2,
      onPress: () => usePhoneCall.setState({ pinned: inFront ? null : id }),
    },
  ];
  if (id !== me) {
    for (const { value, label } of volumeLevels)
      rows.push({
        label,
        icon: Volume2,
        selected: shown.volume === value,
        onPress: () => controls.setVolume(id, value),
      });
    rows.push({
      label: "Mute for me",
      icon: VolumeX,
      selected: shown.volume === 0,
      onPress: () => controls.setVolume(id, shown.volume === 0 ? 1 : 0),
    });
    if (spaceCan(space, "members.remove")) {
      if (shown.hand)
        rows.push({
          label: "Lower their hand",
          icon: Hand,
          onPress: () => controls.lowerHandOf(id),
        });
      if (shown.micOn)
        rows.push({
          label: "Mute for everyone",
          icon: MicOff,
          onPress: () => controls.moderate(id, "mute"),
        });
      rows.push({
        label: "Remove from call",
        icon: UserMinus,
        danger: true,
        onPress: () => controls.moderate(id, "remove"),
      });
    }
  }
  return <ActionSheet open={Boolean(person)} onClose={onClose} label={name(shown)} rows={rows} />;
}
