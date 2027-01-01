import { ConfirmSheet, GroupRow, Notice, RowGroup } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { HardDrive, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { sizeText } from "@/features/library/kinds";
import { cachedBytes, clearCached } from "@/state/phoneStorage";
import type { Pages } from "@/app/shell/pages";
import { phoneWord } from "@/app/shell/thisPhone";
import { SettingsPage } from "./SettingsPage";

/** What Misty keeps on this phone to be quick, and a way to be rid of it. */
export function StorageScreen({ navigation }: NativeStackScreenProps<Pages, "Storage">) {
  const [bytes, setBytes] = useState(cachedBytes);
  const [asking, setAsking] = useState(false);
  const [cleared, setCleared] = useState(false);
  return (
    <SettingsPage title={`Storage on this ${phoneWord}`} onBack={navigation.goBack}>
      {cleared ? <Notice className="mx-3" message="Local cache cleared." /> : null}
      <RowGroup note="Pictures, link previews and copies of files that were opened. They come again when you need them. Drafts aren't part of it.">
        <GroupRow label="Local cache" icon={HardDrive} value={bytes ? sizeText(bytes) : "Empty"} />
        <GroupRow
          label="Clear cache"
          icon={Trash2}
          acts
          danger
          disabled={!bytes}
          onPress={() => setAsking(true)}
        />
      </RowGroup>
      <ConfirmSheet
        danger
        open={asking}
        onClose={() => setAsking(false)}
        title="Clear the local cache?"
        body="Nothing is deleted from your Spaces or your computers. Some things load slower the next time."
        confirm="Clear cache"
        onConfirm={async () => {
          await clearCached();
          setBytes(cachedBytes());
          setCleared(true);
        }}
      />
    </SettingsPage>
  );
}
