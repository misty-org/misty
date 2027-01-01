import { ActionSheet, ChoiceRow, GroupRow, RowGroup, SwitchRow } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Moon, Smartphone, Sun, Tablet } from "lucide-react-native";
import { useState } from "react";
import { useAccount, type Theme } from "@/state/accountStore";
import { useLinkCards } from "@/state/linkPreviews";
import { starts, useHomeTab } from "@/app/shell/homeTab";
import type { Pages } from "@/app/shell/pages";
import { onPad, phoneSystem, phoneWord } from "@/app/shell/thisPhone";
import { startNames, themeNames } from "./names";
import { SettingsPage } from "./SettingsPage";

const icons = { system: onPad ? Tablet : Smartphone, light: Sun, dark: Moon } as const;

/** Whether Misty is light or dark, the page it opens on, and what it shows under a link. The size of its text is iOS's own setting. */
export function AppearanceScreen({ navigation }: NativeStackScreenProps<Pages, "Appearance">) {
  const { theme, setTheme } = useAccount();
  const { on: cards, setOn: setCards } = useLinkCards();
  const start = useHomeTab((state) => state.start);
  const [choosing, setChoosing] = useState(false);
  return (
    <SettingsPage title="Appearance" onBack={navigation.goBack}>
      <RowGroup note={`Text follows the size set in ${phoneSystem}.`}>
        {(Object.keys(icons) as Theme[]).map((value) => (
          <ChoiceRow
            key={value}
            label={themeNames[value]}
            line={value === "system" ? `Follows your ${phoneWord}` : undefined}
            icon={icons[value]}
            selected={theme === value}
            onPress={() => setTheme(value)}
          />
        ))}
      </RowGroup>
      <RowGroup>
        <GroupRow
          acts
          label="Open Misty on"
          value={startNames[start]}
          onPress={() => setChoosing(true)}
        />
        <SwitchRow
          label="Link previews"
          line="Cards under links in chats and replies."
          on={cards}
          onChange={setCards}
        />
      </RowGroup>
      <ActionSheet
        open={choosing}
        onClose={() => setChoosing(false)}
        title="Open Misty on"
        rows={starts.map((tab) => ({
          label: startNames[tab],
          selected: tab === start,
          onPress: () => useHomeTab.setState({ start: tab }),
        }))}
      />
    </SettingsPage>
  );
}
