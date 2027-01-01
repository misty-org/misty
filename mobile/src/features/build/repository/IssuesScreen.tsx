import { relativeTime } from "@misty/core/git/forgeWords";
import {
  everyIssue,
  issueAuthors,
  issueLabels,
  issueSorts,
  issueStates,
  narrowsIssues,
  shownIssues,
  type IssueSearch,
  type IssueSort,
  type IssueStateFilter,
} from "@misty/core/git/issueList";
import type { ForgeIssue } from "@misty/core/git/repositoryTypes";
import {
  ActionSheet,
  Button,
  ChoiceGroup,
  EmptyState,
  Icon,
  IconButton,
  Press,
  PropertyChip,
  SearchField,
  Text,
  keyboardDismissMode,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { ArrowUpDown, CircleCheck, CircleDot, Plus, Tag, User } from "lucide-react-native";
import { useMemo, useState } from "react";
import { FlatList, ScrollView, View } from "react-native";
import { useAsked } from "@/state/asked";
import type { Pages } from "@/app/shell/pages";
import { AskedPage, useWorkspace } from "./AskedPage";
import { isOpen } from "./forgeItem";
import { ForgeLabels } from "./ForgeLabels";

const states = Object.entries(issueStates).map(([value, label]) => ({
  value: value as IssueStateFilter,
  label,
}));

export function IssuesScreen({ route, navigation }: NativeStackScreenProps<Pages, "Issues">) {
  const { workspaceId } = route.params;
  const { computer, where } = useWorkspace(workspaceId);
  const [filter, setFilter] = useState<IssueStateFilter>("open");
  const asked = useAsked(computer?.id, "issues.list", { workspace: workspaceId, filter });
  const create = () => navigation.navigate("NewIssue", { workspaceId });
  return (
    <AskedPage
      title="Issues"
      line={where}
      onBack={navigation.goBack}
      label="Reading the issues"
      computer={computer}
      asked={asked}
      actions={<IconButton label="New issue" icon={Plus} onPress={create} />}
      over={
        <View className="px-3 pt-3">
          <ChoiceGroup label="Which to show" value={filter} options={states} onChange={setFilter} />
        </View>
      }
    >
      {({ issues }) =>
        issues.length ? (
          <List
            issues={issues}
            onRefresh={asked.reload}
            onOpen={(number) => navigation.navigate("Issue", { workspaceId, number, filter })}
          />
        ) : (
          <EmptyState
            title={filter === "all" ? "No issues yet" : `No ${filter} issues`}
            action={filter === "closed" ? undefined : { label: "New issue", onPress: create }}
          />
        )
      }
    </AskedPage>
  );
}

function List({
  issues,
  onRefresh,
  onOpen,
}: {
  issues: ForgeIssue[];
  onRefresh: () => Promise<unknown>;
  onOpen: (number: number) => void;
}) {
  const [search, setSearch] = useState(everyIssue);
  const [picking, setPicking] = useState<"sort" | "label" | "author">("sort");
  const [open, setOpen] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const shown = useMemo(() => shownIssues(issues, search), [issues, search]);
  const change = (next: Partial<IssueSearch>) => setSearch((now) => ({ ...now, ...next }));
  const pick = (what: typeof picking) => {
    setPicking(what);
    setOpen(true);
  };
  const names = picking === "label" ? issueLabels(issues) : issueAuthors(issues);
  const rows =
    picking === "sort"
      ? (Object.entries(issueSorts) as [IssueSort, string][]).map(([sort, label]) => ({
          label,
          selected: search.sort === sort,
          onPress: () => change({ sort }),
        }))
      : ["", ...names].map((name) => ({
          label: name || (picking === "label" ? "All labels" : "All authors"),
          selected: search[picking] === name,
          onPress: () => change({ [picking]: name }),
        }));
  const mark = (icon: typeof Tag) => <Icon icon={icon} size="detail" color="cream-muted" />;
  return (
    <>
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
          <View className="gap-2 py-3">
            <SearchField
              label="Search issues"
              value={search.query}
              onChangeText={(query) => change({ query })}
              className="mx-3"
            />
            <ScrollView
              horizontal
              showsHorizontalScrollIndicator={false}
              keyboardShouldPersistTaps="handled"
              contentContainerClassName="gap-1.5 px-3"
            >
              <PropertyChip
                label="Sort"
                value={issueSorts[search.sort]}
                mark={mark(ArrowUpDown)}
                onPress={() => pick("sort")}
              />
              <PropertyChip
                label="Label"
                value={search.label || "Label"}
                empty={!search.label}
                selected={Boolean(search.label)}
                mark={mark(Tag)}
                onPress={() => pick("label")}
              />
              <PropertyChip
                label="Author"
                value={search.author || "Author"}
                empty={!search.author}
                selected={Boolean(search.author)}
                mark={mark(User)}
                onPress={() => pick("author")}
              />
            </ScrollView>
          </View>
        }
        ListEmptyComponent={
          <View className="items-center gap-3 p-6">
            <Text tone="muted">No matching issues</Text>
            {narrowsIssues(search) ? (
              <Button
                label="Clear filters"
                onPress={() => change({ query: "", label: "", author: "" })}
              />
            ) : null}
          </View>
        }
        renderItem={({ item }) => <Row issue={item} onPress={() => onOpen(item.number)} />}
      />
      <ActionSheet
        open={open}
        onClose={() => setOpen(false)}
        label={picking === "sort" ? "Sort" : picking === "label" ? "Label" : "Author"}
        rows={rows}
      />
    </>
  );
}

/** Whether an issue is open, in the color that always has. */
export const IssueMark = ({ issue }: { issue: Pick<ForgeIssue, "state"> }) => (
  <Icon
    icon={isOpen(issue) ? CircleDot : CircleCheck}
    color={isOpen(issue) ? "tone-green" : "tone-violet"}
  />
);

function Row({ issue, onPress }: { issue: ForgeIssue; onPress: () => void }) {
  return (
    <Press
      scrolls
      wash="bg-row-active"
      accessibilityLabel={[
        issue.title,
        `number ${issue.number}`,
        isOpen(issue) ? "Open" : "Closed",
        issue.author,
        ...issue.labels,
      ]
        .filter(Boolean)
        .join(", ")}
      className="flex-row gap-3 px-4 py-2.5"
      onPress={onPress}
    >
      <View className="pt-0.5">
        <IssueMark issue={issue} />
      </View>
      <View className="min-w-0 flex-1 gap-1">
        <View>
          <Text numberOfLines={2}>{issue.title}</Text>
          <Text size="meta" tone="muted">
            {[
              `#${issue.number}`,
              issue.author || "unknown",
              relativeTime(issue.updatedAt || issue.createdAt),
            ]
              .filter(Boolean)
              .join(" · ")}
          </Text>
        </View>
        {issue.labels.length ? (
          <View className="flex-row flex-wrap gap-1.5">
            <ForgeLabels labels={issue.labels} colors={issue.labelColors} most={3} />
          </View>
        ) : null}
      </View>
    </Press>
  );
}
