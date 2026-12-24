import { extractBotCodeReview } from "@misty/work/bots/bot_code_review";
import { DiffView, EmptyState, IconButton, PageHeader, useDiffRows } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { WrapText } from "lucide-react-native";
import { useMemo } from "react";
import { View } from "react-native";
import { useBots } from "@/model/bot_store";
import { useDiffLook } from "@/model/diff_look";
import type { Pages } from "@/shell/pages";
import { reviewFiles } from "./code_review";

/** One file a Bot's job changed. */
export function JobFileScreen({ route, navigation }: NativeStackScreenProps<Pages, "BotJobFile">) {
  const { botId, id, path } = route.params;
  const job = useBots((state) => state.jobsByBot[botId]?.find((item) => item.id === id));
  const { wrap, hideWhitespace } = useDiffLook();
  const input = useMemo(() => {
    const review = job && extractBotCodeReview(job);
    const file = review ? reviewFiles(review).find((item) => item.path === path) : undefined;
    return file && { path, patch: file.patch };
  }, [job, path]);
  const rows = useDiffRows(input, hideWhitespace);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={path.split("/").at(-1) ?? path} line={path} onBack={navigation.goBack} actions={<IconButton label="Wrap lines" icon={WrapText} active={wrap} onPress={() => useDiffLook.setState({ wrap: !wrap })} />} />
      {rows.length ? <DiffView rows={rows} wrap={wrap} /> : <EmptyState title="No changed lines to show" line="Only the file's name or mode changed, or it isn't text." />}
    </View>
  );
}
