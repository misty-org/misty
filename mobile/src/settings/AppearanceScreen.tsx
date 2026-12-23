import { ChoiceRow, RowGroup } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Moon, Smartphone, Sun } from "lucide-react-native";
import { useAccount, type Theme } from "@/model/account_store";
import type { Pages } from "@/shell/pages";
import { themeNames } from "./names";
import { SettingsPage } from "./SettingsPage";

const icons = { system: Smartphone, light: Sun, dark: Moon } as const;

/** Whether Misty is light or dark. The size of its text is iOS's own setting. */
export function AppearanceScreen({ navigation }: NativeStackScreenProps<Pages, "Appearance">) {
  const { theme, setTheme } = useAccount();
  return (
    <SettingsPage title="Appearance" onBack={navigation.goBack}>
      <RowGroup note="Text follows the size set in iOS.">
        {(Object.keys(icons) as Theme[]).map((value) => (
          <ChoiceRow key={value} label={themeNames[value]} line={value === "system" ? "Follows your phone" : undefined} icon={icons[value]} selected={theme === value} onPress={() => setTheme(value)} />
        ))}
      </RowGroup>
    </SettingsPage>
  );
}
