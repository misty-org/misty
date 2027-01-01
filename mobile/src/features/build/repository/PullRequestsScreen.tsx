import { prStateLabel, prStateTone, relativeTime, reviewBadge } from "@misty/core/git/forgeWords";
import type { PullRequestFilter } from "@misty/core/git/repositoryRequests";
import type { ForgePullRequest } from "@misty/core/git/repositoryTypes";
import { checkList, hasMergeConflict } from "@misty-ui/shared/review";
import {
  Badge,
  Button,
  ChoiceGroup,
  ConfirmSheet,
  EmptyState,
  Field,
  Icon,
  IconButton,
  Press,
  RowGroup,
  SearchField,
  SwitchRow,
  Text,
  keyboardDismissMode,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  FilePenLine,
  GitMerge,
  GitPullRequest,
  GitPullRequestClosed,
  GitPullRequestDraft,
  Plus,
} from "lucide-react-native";
import { useState } from "react";
import { FlatList, View } from "react-native";
import { AskAgentSheet } from "@/features/build/AskAgent";
import { askWorkspace, useAsked, useDoing } from "@/state/asked";
import type { Pages } from "@/app/shell/pages";
import { AskedPage, useWorkspace } from "./AskedPage";
import { askForDraft } from "./sourceDraft";

const filters: { value: PullRequestFilter; label: string }[] = [
  { value: "open", label: "Open" },
  { value: "merged", label: "Merged" },
  { value: "closed", label: "Closed" },
  { value: "all", label: "All" },
];

export function PullRequestsScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "PullRequests">) {
  const { workspaceId } = route.params;
  const { computer, where } = useWorkspace(workspaceId);
  const [filter, setFilter] = useState<PullRequestFilter>("open");
  const [creating, setCreating] = useState(false);
  const asked = useAsked(computer?.id, "pulls.list", { workspace: workspaceId, filter });
  return (
    <>
      <AskedPage
        title="Pull requests"
        line={where}
        onBack={navigation.goBack}
        label="Reading the pull requests"
        computer={computer}
        asked={asked}
        actions={
          <IconButton label="New pull request" icon={Plus} onPress={() => setCreating(true)} />
        }
        over={
          <View className="px-3 pt-3">
            <ChoiceGroup
              label="Which to show"
              value={filter}
              options={filters}
              onChange={setFilter}
            />
          </View>
        }
      >
        {({ pulls }) => (
          <List
            pulls={pulls}
            filter={filter}
            onRefresh={asked.reload}
            onNew={() => setCreating(true)}
            onOpen={(number) => navigation.navigate("PullRequest", { workspaceId, number, filter })}
          />
        )}
      </AskedPage>
      <NewPullRequest
        key={String(creating)}
        open={creating}
        onClose={() => setCreating(false)}
        workspaceId={workspaceId}
      />
      <AskAgentSheet />
    </>
  );
}

function List({
  pulls,
  filter,
  onRefresh,
  onNew,
  onOpen,
}: {
  pulls: ForgePullRequest[];
  filter: PullRequestFilter;
  onRefresh: () => Promise<unknown>;
  onNew: () => void;
  onOpen: (number: number) => void;
}) {
  const [query, setQuery] = useState("");
  const [refreshing, setRefreshing] = useState(false);
  const wanted = query.trim().toLowerCase();
  const shown = wanted
    ? pulls.filter((item) =>
        [item.title, item.author, item.headRef, `#${item.number}`, ...(item.labels ?? [])].some(
          (text) => text.toLowerCase().includes(wanted),
        ),
      )
    : pulls;
  if (!pulls.length)
    return filter === "open" || filter === "all" ? (
      <EmptyState
        title={filter === "open" ? "No open pull requests" : "No pull requests yet"}
        action={{ label: "New pull request", onPress: onNew }}
      />
    ) : (
      <EmptyState title={`No ${filter} pull requests`} />
    );
  return (
    <FlatList
      data={shown}
      keyExtractor={(item) => String(item.number)}
      contentContainerClassName="pb-10"
      keyboardDismissMode={keyboardDismissMode}
      keyboardShouldPersistTaps="handled"
      refreshing={refreshing}
      onRefresh={() => {
        setRefreshing(true);
        void onRefresh().finally(() => setRefreshing(false));
      }}
      ListHeaderComponent={
        <SearchField
          label="Search pull requests"
          value={query}
          onChangeText={setQuery}
          className="m-3"
        />
      }
      ListEmptyComponent={
        <Text tone="muted" className="p-6 text-center">
          No pull requests match this search.
        </Text>
      }
      renderItem={({ item }) => <Row pull={item} onPress={() => onOpen(item.number)} />}
    />
  );
}

const marks = { green: "tone-green", violet: "tone-violet", red: "tone-red" } as const;

/** Where a pull request stands, in the color its state always has. */
export function PullRequestMark({ pull }: { pull: Pick<ForgePullRequest, "state" | "isDraft"> }) {
  const state = pull.state.toLowerCase();
  const tone = prStateTone(pull);
  const glyph =
    state === "merged"
      ? GitMerge
      : state === "closed"
        ? GitPullRequestClosed
        : pull.isDraft
          ? GitPullRequestDraft
          : GitPullRequest;
  return (
    <Icon
      icon={glyph}
      color={tone && tone in marks ? marks[tone as keyof typeof marks] : "cream-muted"}
    />
  );
}

function Row({ pull, onPress }: { pull: ForgePullRequest; onPress: () => void }) {
  const review = reviewBadge(pull.reviewDecision);
  const checks = pull.checks?.length ? checkList(pull.checks) : undefined;
  const conflict = hasMergeConflict(pull.mergeState) && pull.state === "OPEN";
  return (
    <Press
      scrolls
      wash="bg-row-active"
      accessibilityLabel={[
        pull.title,
        `number ${pull.number}`,
        prStateLabel(pull),
        pull.author,
        review?.label,
        checks?.label,
        conflict && "Conflicts",
      ]
        .filter(Boolean)
        .join(", ")}
      className="flex-row gap-3 px-4 py-2.5"
      onPress={onPress}
    >
      <View className="pt-0.5">
        <PullRequestMark pull={pull} />
      </View>
      <View className="min-w-0 flex-1 gap-1">
        <View>
          <Text numberOfLines={2}>{pull.title}</Text>
          <Text size="meta" tone="muted">
            {[`#${pull.number}`, pull.author, relativeTime(pull.updatedAt)]
              .filter(Boolean)
              .join(" · ")}
          </Text>
        </View>
        {review || checks || conflict ? (
          <View className="flex-row flex-wrap gap-1.5">
            {conflict ? <Badge label="Conflicts" tone="red" /> : null}
            {checks ? <Badge label={checks.label} tone={checks.tone} /> : null}
            {review ? <Badge {...review} /> : null}
          </View>
        ) : null}
      </View>
    </Press>
  );
}

function NewPullRequest({
  open,
  onClose,
  workspaceId,
}: {
  open: boolean;
  onClose: () => void;
  workspaceId: string;
}) {
  const [title, setTitle] = useState("");
  const [base, setBase] = useState("");
  const [body, setBody] = useState("");
  const [draft, setDraft] = useState(false);
  const { doing, problem, run } = useDoing();
  // An agent writes it in a conversation, and that opens once this sheet has left.
  const write = () =>
    void run("write", async () => {
      await askForDraft(workspaceId, { kind: "request", base: base.trim() });
      onClose();
    });
  return (
    <ConfirmSheet
      open={open}
      onClose={onClose}
      title="New pull request"
      confirm="Create"
      disabled={!title.trim()}
      onConfirm={() =>
        askWorkspace(workspaceId, "pulls.create", {
          title: title.trim(),
          body: body.trim(),
          base: base.trim() || undefined,
          draft,
        })
      }
    >
      <Field label="Title" value={title} onChangeText={setTitle} />
      <Field
        label="Description"
        placeholder="Describe your changes…"
        multiline
        value={body}
        onChangeText={setBody}
        className="max-h-48 min-h-24"
      />
      <Field
        label="Base branch"
        hint="Left empty, it goes into the repository’s default branch."
        autoCapitalize="none"
        autoCorrect={false}
        value={base}
        onChangeText={setBase}
      />
      <Button
        icon={FilePenLine}
        label="Draft pull request"
        busy={Boolean(doing)}
        className="self-start"
        onPress={write}
      />
      {problem ? (
        <Text size="meta" tone="danger" className="px-1">
          {problem}
        </Text>
      ) : null}
      <View className="-mx-3">
        <RowGroup>
          <SwitchRow label="Create as draft" on={draft} onChange={setDraft} />
        </RowGroup>
      </View>
    </ConfirmSheet>
  );
}
