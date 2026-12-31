import { FormBody, PageHeader } from "@misty-ui/mobile";
import type { ReactNode } from "react";
import { View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";

export type SettingsPageProps = {
  title: string;
  onBack?: () => void;
  actions?: ReactNode;
  foot?: ReactNode;
  clear?: number;
  children: ReactNode;
};

/** One page of the settings: its groups down the page, and a button at its foot if it has one. */
export function SettingsPage({ title, onBack, actions, foot, clear, children }: SettingsPageProps) {
  const { bottom } = useSafeAreaInsets();
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={title} onBack={onBack} actions={actions} />
      <FormBody
        foot={foot}
        footClassName="px-3"
        clear={clear}
        contentStyle={{
          flexGrow: 1,
          gap: 18,
          paddingTop: 13.5,
          paddingBottom: foot ? 18 : bottom + 18,
        }}
      >
        {children}
      </FormBody>
    </View>
  );
}
