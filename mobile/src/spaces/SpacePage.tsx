import { EmptyState, Notice, PageHeader, PaneLoading } from "@misty/ui-native";
import { useEffect, type ReactNode } from "react";
import { View } from "react-native";
import { useSpace, useSpaces, type SpaceRecord } from "@/model/space_store";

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
  const { records, problem: unread, load } = useSpaces();
  useEffect(() => void load(), [load]);
  const wrong = problem ?? (record && unread);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={(record && named?.(record)) || title} line={record?.space.name} onBack={onBack} actions={record && actions?.(record)} />
      {wrong ? <Notice tone="error" message={wrong} action={problem ? undefined : { label: "Try again", onPress: () => void load() }} className="mx-3 mt-3" /> : null}
      {record ? children(record) : records && !unread ? <EmptyState title="You’re not in this Space anymore" /> : <PaneLoading label="Opening the Space" problem={unread} onRetry={() => void load()} />}
    </View>
  );
}
