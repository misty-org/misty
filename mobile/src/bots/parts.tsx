import { IconButton, SectionHeading, Text } from "@misty/ui-native";
import { Plus } from "lucide-react-native";
import type { ReactNode } from "react";
import { View } from "react-native";

/** What a list on a Bot's pages says while it is empty. */
export const Quiet = ({ children }: { children: ReactNode }) => <Text size="meta" tone="muted" className="px-4">{children}</Text>;

export const Section = ({ title, count, add, children }: { title: string; count?: number; add?: { label: string; disabled?: boolean; onPress: () => void }; children: ReactNode }) => (
  <View className="gap-1">
    <SectionHeading title={title} count={count} end={add ? <IconButton icon={Plus} {...add} /> : undefined} />
    {children}
  </View>
);
