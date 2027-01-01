import { relativeTime } from "@misty/core/git/forgeWords";
import type { IssueStateFilter } from "@misty/core/git/issueList";
import {
  clampAutomationListSearchQueryInput,
  filterCount,
  isAutomationListSearchQueryTooLarge,
  trackerGroups,
  unfiltered,
  viewFilters,
  type TrackerFilterValues,
  type TrackerProject,
  type TrackerState,
} from "@misty-ui/shared/review";
import {
  Button,
  ChangeCount,
  ChoiceGroup,
  IconButton,
  Notice,
  PageHeader,
  Press,
  SearchField,
  SectionHeading,
  Text,
  keyboardDismissMode,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { FilterX } from "lucide-react-native";
import { useMemo, useState } from "react";
import { SectionList, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useStore } from "@/state/store";
import type { Pages } from "@/app/shell/pages";
import { ForgeLabels } from "./ForgeLabels";
import { InboxFilters } from "./InboxFilters";
import { InboxViews } from "./InboxViews";
import { useInbox, useSearchFurther, type InboxSource } from "./inboxStore";
import { IssueMark } from "./IssuesScreen";
import { PullRequestMark } from "./PullRequestsScreen";

type Entry = ReturnType<typeof trackerGroups>[number]["entries"][number];

const sources: { value: InboxSource; label: string }[] = [
  { value: "prs", label: "Pull requests" },
  { value: "issues", label: "Issues" },
];
const states: { value: TrackerState; label: string }[] = [
  { value: "open", label: "Open" },
  { value: "closed", label: "Closed" },
  { value: "merged", label: "Merged" },
  { value: "all", label: "All" },
];

/** The pull requests and issues of the open Space's repositories, in one list. */
export function InboxScreen({ navigation }: NativeStackScreenProps<Pages, "Inbox">) {
  const [source, setSource] = useState<InboxSource>("prs");
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Across projects" onBack={navigation.goBack} />
      <View className="px-3 pt-3">
        <ChoiceGroup label="What to show" value={source} options={sources} onChange={setSource} />
      </View>
      <List
        key={source}
        source={source}
        onOpen={({ projectId: workspaceId, number, url }, state) =>
          source === "prs"
            ? navigation.navigate("PullRequest", { workspaceId, number, url, filter: state })
            : navigation.navigate("Issue", {
                workspaceId,
                number,
                url,
                filter: state as IssueStateFilter,
              })
        }
      />
    </View>
  );
}

function List({
  source,
  onOpen,
}: {
  source: InboxSource;
  onOpen: (entry: Entry, state: TrackerState) => void;
}) {
  const prs = source === "prs";
  const [state, setState] = useState<TrackerState>("open");
  const [filters, setFilters] = useState(unfiltered);
  const [refreshing, setRefreshing] = useState(false);
  const { bottom } = useSafeAreaInsets();
  const { projects, results, pending, unread, refresh, retry, more } = useInbox(source, state);
  const asleep = useStore((all) => all.computers).filter((computer) => !computer.online);
  const change = (next: Partial<TrackerFilterValues>) => setFilters((now) => ({ ...now, ...next }));
  const { hiddenProjects, query } = filters;
  const oversized = isAutomationListSearchQueryTooLarge(query);
  const narrowed = Boolean(query.trim()) || filterCount({ ...filters, hiddenProjects: [] }) > 0;
  useSearchFurther(
    source,
    state,
    narrowed && !oversized ? JSON.stringify(filters) : "",
    hiddenProjects,
  );

  const shown = projects.filter((project) => !hiddenProjects.includes(project.id));
  const loaded = useMemo(() => {
    const seen = new Set<string>();
    return projects.flatMap(({ id, name }): TrackerProject[] => {
      const page = results[id]?.page;
      if (!page || hiddenProjects.includes(id)) return [];
      // Two computers can have the same repository.
      const repository = page.repository.toLowerCase();
      if (seen.has(repository)) return [];
      seen.add(repository);
      return [{ ...page, project: name, projectId: id }];
    });
  }, [hiddenProjects, projects, results]);
  const sections = useMemo(
    () =>
      oversized
        ? []
        : trackerGroups(loaded, filters).flatMap(({ key, label, entries }) =>
            entries.length
              ? [
                  {
                    key,
                    title: key === "reviewRequested" && !prs ? "Assigned to me" : label,
                    data: [...entries],
                  },
                ]
              : [],
          ),
    [filters, loaded, oversized, prs],
  );
  const problems = shown.flatMap(({ id, name }) =>
    results[id]?.message ? [{ id, name, message: results[id].message }] : [],
  );
  const rows = loaded.flatMap((project) => project.items);
  const count = sections.reduce((sum, section) => sum + section.data.length, 0);
  const total = loaded.reduce(
    (sum, page) => sum + (page.next ? (page.totalCount ?? Number.NaN) : page.items.length),
    0,
  );
  const hasMore = shown.some(({ id }) => results[id]?.page?.next && !results[id].message);
  const words = prs ? "pull requests" : "issues";
  const partial = Boolean(pending) || problems.length > 0 || hasMore;
  const said = [
    `${count} ${count === 1 ? words.slice(0, -1) : words}`,
    ...(count !== rows.length || hasMore
      ? [
          `${rows.length}${Number.isFinite(total) && total > rows.length ? ` of ${total}` : ""} loaded`,
        ]
      : []),
    ...(pending ? [`loading ${pending} ${pending === 1 ? "project" : "projects"}`] : []),
  ].join(", ");
  return (
    <SectionList
      sections={sections}
      keyExtractor={(item) => item.url}
      stickySectionHeadersEnabled={false}
      contentContainerStyle={{ paddingBottom: bottom + 18 }}
      keyboardDismissMode={keyboardDismissMode}
      keyboardShouldPersistTaps="handled"
      refreshing={refreshing}
      onRefresh={() => {
        setRefreshing(true);
        void refresh().finally(() => setRefreshing(false));
      }}
      ListHeaderComponent={
        <View className="gap-2 pt-3">
          <View className="px-3">
            <ChoiceGroup
              label="State"
              value={state}
              options={prs ? states : states.filter((each) => each.value !== "merged")}
              onChange={setState}
            />
          </View>
          <View className="flex-row items-center gap-1 px-3">
            <SearchField
              label={`Search ${words}`}
              value={query}
              onChangeText={(text) => change({ query: clampAutomationListSearchQueryInput(text) })}
              className="flex-1"
            />
            <InboxViews
              source={source}
              filters={filters}
              state={state}
              onApply={(preferences) => {
                setFilters(viewFilters(preferences));
                setState(preferences.state);
              }}
            />
            {narrowed || hiddenProjects.length || state !== "open" ? (
              <IconButton
                label="Clear filters"
                icon={FilterX}
                onPress={() => {
                  setFilters(unfiltered);
                  setState("open");
                }}
              />
            ) : null}
          </View>
          <InboxFilters
            source={source}
            filters={filters}
            projects={projects}
            rows={rows}
            onChange={change}
          />
          <View accessibilityLiveRegion="polite" className="min-h-8 flex-row items-center px-4">
            <Text size="meta" tone="muted" className="min-w-0 flex-1 tabular-nums">
              {said}
            </Text>
            {problems.length || unread.length ? (
              <Button
                size="sm"
                variant="quiet"
                label="Retry"
                disabled={Boolean(pending)}
                onPress={() => void retry()}
              />
            ) : null}
          </View>
          {unread.map(({ name, message }) => (
            <Notice key={name} tone="error" message={`${name}: ${message}`} className="mx-3" />
          ))}
          {problems.map(({ id, name, message }) => (
            <Notice key={id} tone="error" message={`${name}: ${message}`} className="mx-3" />
          ))}
          {asleep.length ? (
            <Text
              size="meta"
              tone="muted"
              className="px-4"
            >{`${asleep.map((computer) => computer.name).join(", ")} ${asleep.length === 1 ? "is" : "are"} asleep or offline, so what is only there isn’t shown.`}</Text>
          ) : null}
          {loaded.some((project) => !project.viewer) ? (
            <Text size="meta" tone="muted" className="px-4">
              Personal filters are unavailable for projects without a provider identity.
            </Text>
          ) : null}
        </View>
      }
      ListEmptyComponent={
        pending ? undefined : (
          <Text tone="muted" className="p-6 text-center">
            {oversized
              ? "Search text exceeds 2 KB."
              : rows.length
                ? `No matching ${words}${partial ? " loaded yet" : ""}`
                : `No ${words} loaded`}
          </Text>
        )
      }
      ListFooterComponent={
        hasMore ? (
          <Button
            variant="quiet"
            label="Load more"
            busy={Boolean(pending)}
            className="mt-2 self-center"
            onPress={() => void more(hiddenProjects)}
          />
        ) : undefined
      }
      renderSectionHeader={({ section }) =>
        section.title ? <SectionHeading title={section.title} count={section.data.length} /> : null
      }
      renderItem={({ item }) => <Row entry={item} prs={prs} onPress={() => onOpen(item, state)} />}
    />
  );
}

function Row({ entry, prs, onPress }: { entry: Entry; prs: boolean; onPress: () => void }) {
  const { title, number, project, author, labels, stats, isDraft } = entry;
  const state = entry.state.toLowerCase();
  return (
    <Press
      scrolls
      wash="bg-row-active"
      accessibilityLabel={[
        title,
        project,
        `number ${number}`,
        isDraft && state === "open" ? "Draft" : state,
        author?.login,
        ...labels,
      ]
        .filter(Boolean)
        .join(", ")}
      className="flex-row gap-3 px-4 py-2.5"
      onPress={onPress}
    >
      <View className="pt-0.5">
        {prs ? <PullRequestMark pull={entry} /> : <IssueMark issue={entry} />}
      </View>
      <View className="min-w-0 flex-1 gap-1">
        <View>
          <Text numberOfLines={2}>{title}</Text>
          <Text size="meta" tone="muted">
            {[`${project} #${number}`, author?.login, relativeTime(entry.updatedAt)]
              .filter(Boolean)
              .join(" · ")}
          </Text>
        </View>
        {labels.length ? (
          <View className="flex-row flex-wrap gap-1.5">
            <ForgeLabels labels={labels} most={3} />
          </View>
        ) : null}
      </View>
      {prs && stats ? (
        <View className="pt-0.5">
          <ChangeCount added={stats.additions} removed={stats.deletions} />
        </View>
      ) : null}
    </Press>
  );
}
