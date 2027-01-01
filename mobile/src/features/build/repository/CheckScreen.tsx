import { checkJobFailed, type CheckJob } from "@misty-ui/shared/review";
import { rerunWords } from "@misty/core/git/forgeItems";
import {
  ActionSheet,
  Button,
  ButtonPair,
  ConfirmSheet,
  GroupRow,
  IconButton,
  Notice,
  RowGroup,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import { Copy, ExternalLink } from "lucide-react-native";
import { useState } from "react";
import { Linking, ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { askWorkspace, useAsked } from "@/state/asked";
import type { Pages } from "@/app/shell/pages";
import { AskedPage, useWorkspace } from "./AskedPage";
import { providerOf } from "./forgeItem";

const said = ({ state }: CheckJob) => {
  const words = state.replaceAll("_", " ");
  return words.charAt(0).toUpperCase() + words.slice(1);
};

/** What a check's jobs printed, read on the computer with the sign-in it has. */
export function CheckScreen({ route, navigation }: NativeStackScreenProps<Pages, "Check">) {
  const { workspaceId, open, ...target } = route.params;
  const { computer, where } = useWorkspace(workspaceId);
  const { bottom } = useSafeAreaInsets();
  const [picked, setPicked] = useState<number>();
  const [choosing, setChoosing] = useState(false);
  const [asking, setAsking] = useState(false);
  const [asked, setAsked] = useState(false);
  const log = useAsked(computer?.id, "pulls.check", {
    workspace: workspaceId,
    ...target,
    job: picked,
  });
  return (
    <AskedPage
      title={target.name}
      line={where}
      onBack={navigation.goBack}
      label="Reading what it printed"
      computer={computer}
      asked={log}
      actions={
        <IconButton
          label="Open the check"
          icon={ExternalLink}
          onPress={() => void Linking.openURL(target.checkUrl)}
        />
      }
    >
      {({ jobs, selected, viewer, excerpt, logUnavailable, hasMore }) => {
        const job = jobs.find((item) => item.id === selected);
        const failed = job && checkJobFailed(job);
        return (
          <>
            <ScrollView
              className="flex-1"
              contentContainerClassName="gap-3 pt-3"
              contentContainerStyle={{ paddingBottom: bottom + 18 }}
            >
              {asked ? <Notice message={rerunWords.asked} className="mx-3" /> : null}
              <RowGroup note={hasMore ? rerunWords.more : undefined}>
                <GroupRow
                  label={job?.name ?? "Choose a job"}
                  line={job?.failedSteps.length ? job.failedSteps.join(" · ") : undefined}
                  value={job && said(job)}
                  tone={failed ? "danger" : undefined}
                  acts={jobs.length < 2}
                  onPress={jobs.length > 1 ? () => setChoosing(true) : undefined}
                />
              </RowGroup>
              {excerpt ? (
                <View className="mx-3 overflow-hidden rounded-xl bg-row-hover">
                  <View className="min-h-10 flex-row items-center justify-between pl-3">
                    <Text size="meta" tone="muted">
                      {excerpt.truncated ? "The end of the log" : "Job output"}
                    </Text>
                    <IconButton
                      label="Copy the output"
                      icon={Copy}
                      onPress={() => void Clipboard.setStringAsync(excerpt.text)}
                    />
                  </View>
                  <ScrollView horizontal contentContainerClassName="px-3 pb-3">
                    <Text mono selectable size="meta">
                      {excerpt.text}
                    </Text>
                  </ScrollView>
                </View>
              ) : null}
              {logUnavailable ? (
                <Text size="meta" tone="muted" className="px-4">
                  {rerunWords.unread}
                </Text>
              ) : null}
              {failed && open && !viewer ? (
                <Text size="meta" tone="muted" className="px-4">
                  {rerunWords.signIn}
                </Text>
              ) : null}
              <ButtonPair className="px-3">
                {[
                  <Button
                    key="refresh"
                    size="lg"
                    variant="secondary"
                    label="Refresh"
                    busy={log.loading}
                    onPress={() => void log.reload()}
                  />,
                  ...(failed && open && viewer
                    ? [
                        <Button
                          key="rerun"
                          size="lg"
                          variant="primary"
                          label="Rerun"
                          disabled={asked}
                          onPress={() => setAsking(true)}
                        />,
                      ]
                    : []),
                ]}
              </ButtonPair>
            </ScrollView>
            <ActionSheet
              open={choosing}
              onClose={() => setChoosing(false)}
              label="Job"
              rows={jobs.map((item) => ({
                label: item.name,
                detail: said(item),
                selected: item.id === selected,
                onPress: () => {
                  setAsked(false);
                  setPicked(item.id);
                },
              }))}
            />
            <ConfirmSheet
              open={asking}
              onClose={() => setAsking(false)}
              title={rerunWords.title}
              body={
                job && viewer
                  ? rerunWords.body(
                      job.name,
                      target.headSha,
                      viewer.login,
                      providerOf(target) ?? "GitHub",
                    )
                  : undefined
              }
              confirm="Rerun"
              onConfirm={async () => {
                if (!job || !viewer) return;
                await askWorkspace(workspaceId, "pulls.check.rerun", { ...target, job, viewer });
                setAsked(true);
              }}
            />
          </>
        );
      }}
    </AskedPage>
  );
}
