import { ChoiceRow, RowGroup, SwitchRow } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Moon, Smartphone, Sun, Tablet } from "lucide-react-native";
import { useAccount, type Theme } from "@/model/account_store";
import { useLinkCards } from "@/model/link_previews";
import type { Pages } from "@/shell/pages";
import { onPad, phoneSystem, phoneWord } from "@/shell/this_phone";
import { themeNames } from "./names";
import { SettingsPage } from "./SettingsPage";

const icons = { system: onPad ? Tablet : Smartphone, light: Sun, dark: Moon } as const;

/** Whether Misty is light or dark, and what it shows under a link. The size of its text is iOS's own setting. */
export function AppearanceScreen({ navigation }: NativeStackScreenProps<Pages, "Appearance">) {
  const { theme, setTheme } = useAccount();
  const { on: cards, setOn: setCards } = useLinkCards();
  return (
    <SettingsPage title="Appearance" onBack={navigation.goBack}>
      <RowGroup note={`Text follows the size set in ${phoneSystem}.`}>
        {(Object.keys(icons) as Theme[]).map((value) => (
          <ChoiceRow key={value} label={themeNames[value]} line={value === "system" ? `Follows your ${phoneWord}` : undefined} icon={icons[value]} selected={theme === value} onPress={() => setTheme(value)} />
        ))}
      </RowGroup>
      <RowGroup>
        <SwitchRow label="Link previews" line="Cards under links in chats and replies." on={cards} onChange={setCards} />
      </RowGroup>
    </SettingsPage>
  );
}
