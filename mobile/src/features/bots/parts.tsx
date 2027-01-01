import { Icon, IconButton, SectionHeading, Text } from "@misty-ui/mobile";
import { Plus, type LucideIcon } from "lucide-react-native";
import type { ReactNode } from "react";
import { View } from "react-native";

/** What a list on a Bot's pages says while it is empty. */
export const Quiet = ({ children }: { children: ReactNode }) => (
  <Text size="meta" tone="muted" className="px-4">
    {children}
  </Text>
);

export const Section = ({
  title,
  count,
  add,
  children,
}: {
  title: string;
  count?: number;
  add?: { label: string; disabled?: boolean; onPress: () => void };
  children: ReactNode;
}) => (
  <View className="gap-1">
    <SectionHeading
      title={title}
      count={count}
      end={add ? <IconButton icon={Plus} {...add} /> : undefined}
    />
    {children}
  </View>
);

/** Something a job left behind, in its chat: what it is, and what can be done about it. */
export const Left = ({
  icon,
  face,
  title,
  line,
  end,
  actions,
  children,
}: {
  icon?: LucideIcon;
  face?: ReactNode;
  title: string;
  line?: string;
  end?: ReactNode;
  actions?: ReactNode;
  children?: ReactNode;
}) => (
  <View className="mx-3 gap-3 rounded-xl bg-row-hover p-3.5">
    <View className="flex-row items-start gap-3">
      {face ??
        (icon ? (
          <View className="h-[22px] justify-center">
            <Icon icon={icon} color="cream-muted" />
          </View>
        ) : null)}
      <View className="min-w-0 flex-1">
        <Text tone="bright" weight="medium">
          {title}
        </Text>
        {line ? (
          <Text size="meta" tone="muted">
            {line}
          </Text>
        ) : null}
      </View>
      {end}
    </View>
    {children}
    {actions ? <View className="flex-row flex-wrap justify-end gap-2">{actions}</View> : null}
  </View>
);
