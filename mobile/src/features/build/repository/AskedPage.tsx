import { EmptyState, Notice, PageHeader, PaneLoading } from "@misty-ui/mobile";
import type { ReactNode } from "react";
import { View } from "react-native";
import { workspaceGone } from "@/state/asked";
import { useStore } from "@/state/store";

/** A workspace and the computer it is on. */
export function useWorkspace(id: string) {
  const workspace = useStore((state) => state.workspaces.find((item) => item.id === id));
  const computer = useStore((state) =>
    state.computers.find((item) => item.id === workspace?.computerId),
  );
  return {
    workspace,
    computer,
    where: [workspace?.name, computer?.name].filter(Boolean).join(" · "),
  };
}

export type AskedPageProps<Answer> = {
  title: string;
  line?: string;
  onBack: () => void;
  onPress?: () => void;
  actions?: ReactNode;
  /** What is being read, for the spinner. */
  label: string;
  computer?: { name: string; online: boolean };
  /** Said when there is no computer to ask. */
  nowhere?: string;
  asked: { answer?: Answer; problem?: string; loading: boolean; reload: () => unknown };
  /** Why the last thing done here failed. */
  problem?: string;
  /** Stays in place over what was asked, such as which list is shown. */
  over?: ReactNode;
  children: (answer: Answer) => ReactNode;
};

/** A page about something only a computer knows, so it has to be awake. What it said last stays while it is asked again. */
export function AskedPage<Answer>({
  title,
  line,
  onBack,
  onPress,
  actions,
  label,
  computer,
  nowhere = workspaceGone,
  asked,
  problem,
  over,
  children,
}: AskedPageProps<Answer>) {
  const { answer, reload } = asked;
  const why =
    computer?.online === false
      ? `${computer.name} is asleep or offline. This is read from it, so it has to be awake.`
      : asked.problem;
  const wrong = problem ?? (answer === undefined ? undefined : why);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={title}
        line={line}
        onBack={onBack}
        onPress={onPress}
        actions={answer === undefined ? undefined : actions}
      />
      {over}
      {wrong ? (
        <Notice
          tone="error"
          message={wrong}
          action={problem ? undefined : { label: "Try again", onPress: () => void reload() }}
          className="mx-3 mt-3"
        />
      ) : null}
      {!computer ? (
        <EmptyState title={nowhere} />
      ) : answer === undefined ? (
        <PaneLoading label={label} problem={why} onRetry={() => void reload()} />
      ) : (
        children(answer)
      )}
    </View>
  );
}
