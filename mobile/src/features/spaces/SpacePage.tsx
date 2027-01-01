import { EmptyState, Notice, PageHeader, PaneLoading } from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { useEffect, type ReactNode } from "react";
import { View } from "react-native";
import { useSpace, useSpaces, type SpaceRecord } from "@/state/spaceStore";
import type { PagesNavigation } from "@/app/shell/pages";

/** A page about one Space. What it showed last stays while the server is asked again. */
export function SpacePage({
  spaceId,
  title,
  named,
  onBack,
  actions,
  problem,
  children,
}: {
  spaceId: string;
  title: string;
  /** The title once the page knows what it is about, such as a role's own name. */
  named?: (record: SpaceRecord) => string | undefined;
  onBack: () => void;
  actions?: (record: SpaceRecord) => ReactNode;
  /** Why the last thing done here failed. */
  problem?: string;
  children: (record: SpaceRecord) => ReactNode;
}) {
  const record = useSpace(spaceId);
  const { records, closed, problem: unread, load } = useSpaces();
  const shut = record ? undefined : closed.find((space) => space.id === spaceId);
  const navigation = useNavigation<PagesNavigation>();
  useEffect(() => void load(), [load]);
  const wrong = problem ?? (record && unread);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={(record && named?.(record)) || title}
        line={record?.space.name}
        onBack={onBack}
        actions={record && actions?.(record)}
      />
      {wrong ? (
        <Notice
          tone="error"
          message={wrong}
          action={problem ? undefined : { label: "Try again", onPress: () => void load() }}
          className="mx-3 mt-3"
        />
      ) : null}
      {record ? (
        children(record)
      ) : shut ? (
        <EmptyState
          title={`${shut.name} asks for two-factor authentication`}
          line="Turn it on for your account to open this Space."
          action={{ label: "Turn on", onPress: () => navigation.navigate("TwoFactor") }}
        />
      ) : records && !unread ? (
        <EmptyState title="You’re not in this Space anymore" />
      ) : (
        <PaneLoading label="Opening the Space" problem={unread} onRetry={() => void load()} />
      )}
    </View>
  );
}
