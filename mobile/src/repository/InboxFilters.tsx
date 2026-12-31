import {
  clampAutomationListSearchQueryInput,
  issueFilterAssigneeChoices,
  issueFilterLabelChoices,
  labelLimit,
  type TrackerFilterValues,
  type TrackerRecord,
} from "@misty-ui/shared/review";
import {
  ActionSheet,
  BottomSheet,
  Button,
  Icon,
  OptionRow,
  PropertyChip,
  SearchField,
  Text,
} from "@misty-ui/mobile";
import {
  ArrowUpDown,
  CircleDashed,
  FolderGit2,
  Tag,
  User,
  UserRoundCheck,
  Users,
  type LucideIcon,
} from "lucide-react-native";
import { useState } from "react";
import { ScrollView } from "react-native";
import type { InboxProject, InboxSource } from "./inboxStore";

type Choice = "involvement" | "order" | "draft" | "projects" | "labels" | "person" | "author";

const orders = {
  involvement: "By involvement",
  updated: "Recently updated",
  created: "Newest first",
} as Record<string, string>;
const drafts = {
  "": "Any draft status",
  draft: "Only drafts",
  ready: "Ready for review",
} as Record<string, string>;
const named = (values: string[]) => [...new Set(values.filter(Boolean))].sort();

/** What narrows a list across repositories, each a chip that opens its choices. */
export function InboxFilters({
  source,
  filters,
  projects,
  rows,
  onChange,
}: {
  source: InboxSource;
  filters: TrackerFilterValues;
  projects: readonly InboxProject[];
  rows: readonly TrackerRecord[];
  onChange: (change: Partial<TrackerFilterValues>) => void;
}) {
  const prs = source === "prs";
  const [choice, setChoice] = useState<Choice>("order");
  const [open, setOpen] = useState(false);
  const close = () => setOpen(false);
  const { hiddenProjects, labels, person, author } = filters;
  const involvements = {
    all: "Everyone",
    authored: "Authored by me",
    reviewing: prs ? "Review requested" : "Assigned to me",
  } as Record<string, string>;
  const chip = (what: Choice, label: string, icon: LucideIcon, value: string, set: boolean) => (
    <PropertyChip
      label={label}
      value={value}
      empty={!set}
      selected={what === "order" ? undefined : set}
      mark={<Icon icon={icon} size="detail" color="cream-muted" />}
      onPress={() => {
        setChoice(what);
        setOpen(true);
      }}
    />
  );
  const single = {
    involvement: { label: "Involvement", options: involvements },
    order: { label: "Sort by", options: orders },
    draft: { label: "Draft status", options: drafts },
  };
  const one =
    choice === "involvement" || choice === "order" || choice === "draft" ? choice : undefined;
  const role = prs ? "Reviewer" : "Assignee";
  return (
    <>
      <ScrollView
        horizontal
        showsHorizontalScrollIndicator={false}
        keyboardShouldPersistTaps="handled"
        contentContainerClassName="gap-1.5 px-3"
      >
        {chip("order", "Sort by", ArrowUpDown, orders[filters.order] ?? "", true)}
        {chip(
          "involvement",
          "Involvement",
          UserRoundCheck,
          involvements[filters.involvement] ?? "",
          filters.involvement !== "all",
        )}
        {prs
          ? chip(
              "draft",
              "Draft status",
              CircleDashed,
              drafts[filters.draft] ?? "",
              Boolean(filters.draft),
            )
          : null}
        {projects.length > 1 || hiddenProjects.length
          ? chip(
              "projects",
              "Projects",
              FolderGit2,
              hiddenProjects.length
                ? `${projects.filter((project) => !hiddenProjects.includes(project.id)).length} projects`
                : "All projects",
              hiddenProjects.length > 0,
            )
          : null}
        {chip(
          "labels",
          "Labels",
          Tag,
          labels.length ? labels.join(", ") : "Labels",
          labels.length > 0,
        )}
        {chip("person", role, Users, person || role, Boolean(person))}
        {chip("author", "Author", User, author || "Author", Boolean(author))}
      </ScrollView>
      <ActionSheet
        open={open && Boolean(one)}
        onClose={close}
        label={one ? single[one].label : ""}
        rows={
          one
            ? Object.entries(single[one].options).map(([value, label]) => ({
                label,
                selected: filters[one] === value,
                onPress: () => onChange({ [one]: value }),
              }))
            : []
        }
      />
      <BottomSheet
        full
        open={open && !one}
        onClose={close}
        title={
          choice === "projects"
            ? "Projects"
            : choice === "labels"
              ? "Labels"
              : choice === "person"
                ? role
                : "Author"
        }
        footer={<Button size="lg" label="Done" onPress={close} className="mx-3 mt-2" />}
      >
        {choice === "projects" ? (
          <>
            <OptionRow
              many
              label="Show all"
              selected={!hiddenProjects.length}
              onPress={() =>
                onChange({
                  hiddenProjects: hiddenProjects.length
                    ? []
                    : projects.map((project) => project.id),
                })
              }
            />
            {projects.map(({ id, name, computer }) => {
              const hidden = hiddenProjects.includes(id);
              return (
                <OptionRow
                  key={id}
                  many
                  label={name}
                  line={computer}
                  selected={!hidden}
                  onPress={() =>
                    onChange({
                      hiddenProjects: hidden
                        ? hiddenProjects.filter((other) => other !== id)
                        : [...hiddenProjects, id],
                    })
                  }
                />
              );
            })}
          </>
        ) : (
          <Names
            key={choice}
            choice={choice}
            prs={prs}
            filters={filters}
            rows={rows}
            onChange={onChange}
            onClose={close}
          />
        )}
      </BottomSheet>
    </>
  );
}

/** Labels, of which there can be several, or one person. */
function Names({
  choice,
  prs,
  filters,
  rows,
  onChange,
  onClose,
}: {
  choice: Choice;
  prs: boolean;
  filters: TrackerFilterValues;
  rows: readonly TrackerRecord[];
  onChange: (change: Partial<TrackerFilterValues>) => void;
  onClose: () => void;
}) {
  const [query, setQuery] = useState("");
  const { labels } = filters;
  const find = (label: string) => (
    <SearchField
      label={label}
      value={query}
      onChangeText={(text) => setQuery(clampAutomationListSearchQueryInput(text))}
      className="mx-3 mb-2"
    />
  );
  if (choice === "labels") {
    const limit = labelLimit(prs);
    const known = named(rows.flatMap((row) => row.labels)).map((name) => ({ name, color: null }));
    const shown = issueFilterLabelChoices(known, labels, query);
    return (
      <>
        {find("Find a label")}
        {labels.length ? (
          <OptionRow label="Clear labels" onPress={() => onChange({ labels: [] })} />
        ) : null}
        {shown.map(({ name }) => {
          const on = labels.includes(name);
          return (
            <OptionRow
              key={name}
              many
              label={name}
              selected={on}
              disabled={!on && labels.length >= limit}
              onPress={() =>
                onChange({
                  labels: on ? labels.filter((label) => label !== name) : [...labels, name],
                })
              }
            />
          );
        })}
        {labels.length >= limit ? (
          <Text
            size="meta"
            tone="muted"
            className="px-4 pt-3"
          >{`Select up to ${limit} labels.`}</Text>
        ) : null}
        {shown.length ? null : (
          <Text tone="muted" className="p-6 text-center">
            No matching labels
          </Text>
        )}
      </>
    );
  }
  const field = choice === "author" ? "author" : "person";
  const chosen = filters[field];
  const people = named(
    field === "author" ? rows.map((row) => row.author) : rows.flatMap((row) => row.people),
  ).map((login) => ({ login, name: null }));
  const pick = (value: string) => {
    onChange({ [field]: value });
    onClose();
  };
  return (
    <>
      {find("Find a person")}
      <OptionRow
        label={field === "author" ? "All authors" : prs ? "All reviewers" : "All assignees"}
        selected={!chosen}
        onPress={() => pick("")}
      />
      {issueFilterAssigneeChoices(people, chosen || undefined, query).map(({ login }) => (
        <OptionRow
          key={login}
          label={login}
          selected={login === chosen}
          onPress={() => pick(login)}
        />
      ))}
    </>
  );
}
