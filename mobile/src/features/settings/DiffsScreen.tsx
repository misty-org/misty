import {
  ChoiceRow,
  DiffBlock,
  RowGroup,
  SectionHeading,
  SwitchRow,
  type DiffColorScheme,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { View } from "react-native";
import { useDiffLook } from "@/state/diffLook";
import type { Pages } from "@/app/shell/pages";
import { SettingsPage } from "./SettingsPage";

const colorNames: Record<DiffColorScheme, string> = {
  "red-green": "Green and red",
  "blue-orange": "Blue and orange",
};
const example = {
  path: "greeting.txt",
  before: "Good morning\nSee you at nine\n",
  after: "Good morning\nSee you at ten\n",
};

/** How changes in files look, in a review, a commit, a pull request and an agent's steps. */
export function DiffsScreen({ navigation }: NativeStackScreenProps<Pages, "Diffs">) {
  const { wrap, hideWhitespace, colors } = useDiffLook();
  return (
    <SettingsPage title="Diffs" onBack={navigation.goBack}>
      <RowGroup>
        <SwitchRow
          label="Wrap long lines"
          line="Off, a long line scrolls sideways"
          on={wrap}
          onChange={(next) => useDiffLook.setState({ wrap: next })}
        />
        <SwitchRow
          label="Hide whitespace changes"
          line="Ignore changes to indentation and trailing spaces"
          on={hideWhitespace}
          onChange={(next) => useDiffLook.setState({ hideWhitespace: next })}
        />
      </RowGroup>
      <View>
        <SectionHeading title="Diff colors" />
        <RowGroup>
          {(Object.keys(colorNames) as DiffColorScheme[]).map((value) => (
            <ChoiceRow
              key={value}
              label={colorNames[value]}
              selected={colors === value}
              onPress={() => useDiffLook.setState({ colors: value })}
            />
          ))}
        </RowGroup>
        <View className="px-3 pt-3">
          <DiffBlock input={example} />
        </View>
      </View>
    </SettingsPage>
  );
}
