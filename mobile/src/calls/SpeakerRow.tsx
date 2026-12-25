import { GroupRow, afterSheet } from "@misty/ui-native";
import { Volume2 } from "lucide-react-native";
import { phoneWord } from "@/shell/this_phone";
import { engine } from "./engine";

/** Where a call is heard. iOS has its own list for this, which opens once the sheet is gone. */
export const SpeakerRow = ({ onClose }: { onClose: () => void }) => (
  <GroupRow
    acts
    label="Speaker"
    line={`This ${phoneWord}, headphones or another speaker`}
    icon={Volume2}
    onPress={() => {
      onClose();
      afterSheet(engine.pickSpeaker);
    }}
  />
);
