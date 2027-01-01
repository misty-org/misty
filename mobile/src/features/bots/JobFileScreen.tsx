import {
  DiffView,
  EmptyState,
  IconButton,
  PageHeader,
  PaneLoading,
  useDiffRows,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { WrapText } from "lucide-react-native";
import { useMemo } from "react";
import { View } from "react-native";
import { useBots, useBotSync } from "@/state/botStore";
import { useDiffLook } from "@/state/diffLook";
import type { Pages } from "@/app/shell/pages";
import { useChangedFile } from "./botChangeReads";

/** One file a Bot's job changed. */
export function JobFileScreen({ route, navigation }: NativeStackScreenProps<Pages, "BotJobFile">) {
  const { botId, id, path } = route.params;
  useBotSync(botId);
  const job = useBots((state) => state.jobsByBot[botId]?.find((item) => item.id === id));
  const { file, loaded, cut, problem, reload } = useChangedFile(job?.device_id, id, path);
  const { wrap, hideWhitespace } = useDiffLook();
  const patch = file?.patch;
  const input = useMemo(() => (patch ? { path, patch } : undefined), [patch, path]);
  const rows = useDiffRows(input, hideWhitespace);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={path.split("/").at(-1) ?? path}
        line={path}
        onBack={navigation.goBack}
        actions={
          <IconButton
            label="Wrap lines"
            icon={WrapText}
            active={wrap}
            onPress={() => useDiffLook.setState({ wrap: !wrap })}
          />
        }
      />
      {!loaded ? (
        <PaneLoading label="Reading the change" problem={problem} onRetry={reload} />
      ) : rows.length ? (
        <DiffView rows={rows} wrap={wrap} />
      ) : cut && !file ? (
        <EmptyState
          title="The change is too big to show whole"
          line="Push the branch to read all of it."
        />
      ) : (
        <EmptyState
          title="No changed lines to show"
          line="Only the file’s name or mode changed, or it isn’t text."
        />
      )}
    </View>
  );
}
