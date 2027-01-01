import {
  chatPull,
  fixChecks,
  setAutoFix,
  setAutoMerge,
  type ChatPull,
  type ChatPullRequest,
  type MergeMethod,
} from "@misty/agent-kit/build/fixes";
import { mergeMethodLabels } from "@misty-ui/shared/review";
import { agoText } from "@misty/core/files/fileKinds";
import {
  Badge,
  Button,
  ButtonPair,
  ChoiceGroup,
  EmptyState,
  GroupRow,
  IconButton,
  Notice,
  RowGroup,
  SwitchRow,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { FileDiff, GitPullRequest, RefreshCw } from "lucide-react-native";
import { useEffect, useState } from "react";
import { View } from "react-native";
import { useAsked, useDoing } from "@/state/asked";
import { millis } from "@/state/buildFollow";
import type { Computer, Conversation } from "@/state/types";
import { MergeSheet } from "@/features/build/repository/PullRequestSheets";
import type { Pages, PagesNavigation } from "@/app/shell/pages";
import { BuildList, BuildPage, Part, useChatBuild } from "./BuildPage";
import {
  autoMergeWords,
  checksLabel,
  fixWords,
  heldUpBy,
  isOpenPull,
  pullBadge,
} from "./pullWords";

/** The pull request a chat works on: how it stands, what Misty does for it, and merging it. */
export function ChatPullScreen({ route, navigation }: NativeStackScreenProps<Pages, "ChatPull">) {
  return (
    <BuildPage id={route.params.conversationId} title="Pull request" onBack={navigation.goBack}>
      {(conversation) => <Pull conversation={conversation} navigation={navigation} />}
    </BuildPage>
  );
}

function Pull({
  conversation,
  navigation,
}: {
  conversation: Conversation;
  navigation: PagesNavigation;
}) {
  const chat = { conversation: conversation.id };
  const { computer, asked } = useChatBuild(conversation, "fixes", "pull", (host) =>
    chatPull(chat, host),
  );
  const { doing, problem, run } = useDoing();
  const { reload } = asked;
  const online = computer?.online ? computer.id : undefined;
  const id = conversation.id;
  // What the computer saw last shows at once, and it asks where the pull request is kept only as the page opens.
  useEffect(() => {
    if (online)
      void chatPull({ conversation: id, look: true }, online).then(reload, () => undefined);
  }, [id, online, reload]);
  const change = (name: string, work: () => Promise<ChatPull>) =>
    void run(name, async () => asked.take(await work()));
  const look = () => change("look", () => chatPull({ ...chat, look: true }, computer?.id));
  return (
    <BuildList
      conversation={conversation}
      title="Pull request"
      label="Reading the pull request"
      computer={computer}
      asked={asked}
      problem={problem}
      onBack={navigation.goBack}
      actions={
        <IconButton label="Look again" icon={RefreshCw} disabled={Boolean(doing)} onPress={look} />
      }
    >
      {({ pull, branch, problem: cannot }) =>
        pull ? (
          <Linked
            pull={pull}
            conversation={conversation}
            computer={computer}
            navigation={navigation}
            doing={doing}
            onFix={(on) => change("fix", () => setAutoFix({ ...chat, on }, computer?.id))}
            onMerge={(on, method) =>
              change("merge", () =>
                setAutoMerge({ ...chat, on, ...(method ? { method } : {}) }, computer?.id),
              )
            }
            onFixOnce={() =>
              void run("once", async () => {
                const { started } = await fixChecks(chat, computer?.id);
                if (!started) throw new Error("There is nothing to fix right now.");
                reload();
              })
            }
            onLook={look}
          />
        ) : (
          <EmptyState
            title="No pull request yet"
            line={
              cannot ||
              (branch
                ? `Ask the agent to open one for ${branch}. It shows here then.`
                : "Ask the agent to open one. It shows here then.")
            }
            action={{ label: "Look again", onPress: look }}
          />
        )
      }
    </BuildList>
  );
}

function Linked({
  pull,
  conversation,
  computer,
  navigation,
  doing,
  onFix,
  onMerge,
  onFixOnce,
  onLook,
}: {
  pull: ChatPullRequest;
  conversation: Conversation;
  computer?: Computer;
  navigation: PagesNavigation;
  doing?: string;
  onFix: (on: boolean) => void;
  onMerge: (on: boolean, method?: MergeMethod) => void;
  onFixOnce: () => void;
  onLook: () => void;
}) {
  const workspaceId = conversation.workspace_id;
  const [merging, setMerging] = useState(false);
  const open = isOpenPull(pull);
  const filter = open ? "open" : pull.state === "merged" ? "merged" : "closed";
  const whole = useAsked(
    computer?.id,
    "pulls.get",
    merging
      ? { workspace: workspaceId, number: pull.number, filter: "open", url: pull.url }
      : undefined,
  );
  const held = heldUpBy(pull);
  const blocked = pull.state === "draft" || pull.conflicts;
  return (
    <>
      <View className="gap-2 px-4">
        <Text selectable size="page" tone="bright" weight="semibold">
          {pull.title || `#${pull.number}`}
        </Text>
        <View className="flex-row flex-wrap items-center gap-1.5">
          <Badge {...pullBadge(pull)} />
          <Badge label={`${pull.head} → ${pull.base}`} tone="blue" />
        </View>
        {pull.seen_at ? (
          <Text
            size="meta"
            tone="muted"
          >{`Read ${agoText(millis(pull.seen_at)).toLowerCase()}`}</Text>
        ) : null}
      </View>
      {pull.problem ? (
        <Notice
          tone="error"
          message={pull.problem}
          action={{ label: "Look again", onPress: onLook }}
          className="mx-3"
        />
      ) : null}
      <RowGroup>
        <GroupRow
          icon={GitPullRequest}
          label={`Open #${pull.number}`}
          line="Its files, checks and comments"
          onPress={() =>
            navigation.navigate("PullRequest", {
              workspaceId,
              number: pull.number,
              filter,
              url: pull.url,
            })
          }
        />
        <GroupRow
          icon={FileDiff}
          label="Changes in the folder"
          onPress={() => navigation.navigate("Changes", { workspaceId })}
        />
      </RowGroup>
      {open ? (
        <>
          <RowGroup>
            <SwitchRow
              label="Auto-fix"
              line={fixWords(pull)}
              on={pull.auto_fix}
              disabled={Boolean(doing)}
              onChange={onFix}
            />
            <SwitchRow
              label="Auto-merge"
              line={autoMergeWords(pull)}
              on={pull.auto_merge}
              disabled={Boolean(doing)}
              onChange={(on) => onMerge(on)}
            />
          </RowGroup>
          {pull.auto_merge && pull.methods.length > 1 ? (
            <View className="px-3">
              <ChoiceGroup
                label="Merge method"
                value={pull.method}
                options={pull.methods.map((value) => ({ value, label: mergeMethodLabels[value] }))}
                onChange={(method) => onMerge(true, method)}
              />
            </View>
          ) : null}
          {held.length ? (
            <Part title="Why it can’t merge yet">
              {held.map((line) => (
                <Text key={line} className="px-4">
                  {line}
                </Text>
              ))}
            </Part>
          ) : (
            <Text
              tone="muted"
              className="px-4"
            >{`${checksLabel(pull.checks)}. Nothing holds it up.`}</Text>
          )}
          {whole.problem && merging ? (
            <Notice
              tone="error"
              message={whole.problem}
              action={{ label: "Try again", onPress: () => void whole.reload() }}
              className="mx-3"
            />
          ) : null}
          <ButtonPair className="px-3">
            {[
              ...(pull.can_fix_checks && !pull.auto_fix
                ? [
                    <Button
                      key="fix"
                      size="lg"
                      label="Fix the checks"
                      busy={doing === "once"}
                      disabled={Boolean(doing)}
                      onPress={onFixOnce}
                    />,
                  ]
                : []),
              <Button
                key="merge"
                size="lg"
                variant="primary"
                label={pull.ready ? "Merge" : "Merge anyway"}
                busy={merging && !whole.answer && !whole.problem}
                disabled={blocked || Boolean(doing)}
                onPress={() => setMerging(true)}
              />,
            ]}
          </ButtonPair>
          {whole.answer ? (
            <MergeSheet
              open={merging}
              pull={whole.answer}
              workspaceId={workspaceId}
              onClose={() => setMerging(false)}
              onMerged={onLook}
            />
          ) : null}
        </>
      ) : null}
    </>
  );
}
