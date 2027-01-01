import {
  EXTERNAL_TITLE_LIMIT,
  externalIssueEdits,
  externalIssueWords,
  externalPriorities,
  externalTrackerName,
  startedChange,
  transitionLabel,
  validExternalKey,
  type ExternalIssueChange,
  type ExternalIssueSnapshot,
  type ExternalIssueTarget,
} from "@misty-ui/shared/review";
import { fitsRequest, tooLongToSend } from "@misty/agent-kit/host/appRequests";
import {
  ActionSheet,
  Button,
  ButtonPair,
  Field,
  FormBody,
  GroupRow,
  Notice,
  PageHeader,
  PaneLoading,
  RowGroup,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useStore } from "@/state/store";
import { useBack } from "@/app/shell/back";
import type { Pages } from "@/app/shell/pages";
import { askTracker } from "./trackerRequests";

/** Writes a Linear or Jira issue, or changes one. What will be saved is shown before it is. */
export function TrackerIssueScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "TrackerIssue">) {
  const { computerId, connection, target: first } = route.params;
  const { provider: tracker, siteUrl } = connection;
  const connectionId = connection.connectionId ?? "";
  const name = externalTrackerName(tracker);
  const linear = tracker === "linear";
  const creating = first.kind === "create";
  const computer = useStore((state) => state.computers.find((item) => item.id === computerId));
  const [key, setKey] = useState(first.key);
  const [source, setSource] = useState<ExternalIssueSnapshot>();
  const [draft, setDraft] = useState<ExternalIssueChange>();
  const [review, setReview] = useState(false);
  // A save that failed may have gone through, so the same draft is never sent twice.
  const [spent, setSpent] = useState(false);
  const [choosing, setChoosing] = useState<"status" | "type" | "priority">("status");
  const [open, setOpen] = useState(false);
  const { doing, problem, run } = useDoing();

  const read = useCallback(
    (target: ExternalIssueTarget) =>
      run("read", async () => {
        const { snapshot } = await askTracker(computerId, "issues.get", {
          tracker,
          connectionId,
          target,
        });
        setSource(snapshot);
        setDraft(startedChange(target, snapshot));
      }),
    [computerId, connectionId, run, tracker],
  );
  useEffect(() => {
    if (first.kind === "edit") void read(first);
  }, [first, read]);

  const { workflow, transition, title, fieldsChanged, jiraMove, oversized, valid } =
    externalIssueEdits(tracker, source, draft);
  const change = draft && { ...draft, title: title ?? draft.title.trim() };
  const tooLong = Boolean(change) && !fitsRequest({ tracker, connectionId, change });
  const edit = (next: Partial<ExternalIssueChange>) =>
    setDraft((now) => now && { ...now, ...next });
  const type = source?.types.find((item) => item.id === draft?.issueType);
  const save = () =>
    void run("save", async () => {
      if (!change || !valid || spent) return;
      setSpent(true);
      try {
        const saved = await askTracker(computerId, creating ? "issues.create" : "items.update", {
          tracker,
          connectionId,
          change,
        });
        navigation.popTo("Trackers", {
          computerId,
          saved: { tracker, key: saved.key, at: Date.now() },
        });
      } catch (error) {
        setReview(false);
        const why = error instanceof Error ? error.message : "";
        const unsure = externalIssueWords.unsure(tracker);
        throw new Error(why && why !== unsure ? `${why} ${unsure}` : unsure);
      }
    });
  const back = () => {
    if (doing === "save") return;
    if (review) setReview(false);
    else navigation.goBack();
  };
  const held = review || doing === "save";
  useBack(held, back);
  useEffect(() => navigation.setOptions({ gestureEnabled: !held }), [held, navigation]);
  const choose = (what: typeof choosing) => {
    setChoosing(what);
    setOpen(true);
  };

  const rows = !draft
    ? []
    : choosing === "status"
      ? [
          {
            label: workflow?.name ?? "",
            selected: !draft.transitionId,
            onPress: () => edit({ transitionId: undefined }),
          },
          ...(workflow?.options ?? []).map((row) => ({
            label: transitionLabel(row),
            selected: row.id === draft.transitionId,
            onPress: () => edit({ transitionId: row.id }),
          })),
        ]
      : choosing === "type"
        ? (source?.types ?? []).map((row) => ({
            label: row.name,
            selected: row.id === draft.issueType,
            onPress: () => edit({ issueType: row.id }),
          }))
        : externalPriorities.map((label, priority) => ({
            label,
            selected: priority === draft.priority,
            onPress: () => edit({ priority }),
          }));

  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={review ? "Review changes" : creating ? `New ${name} issue` : `Edit ${first.key}`}
        line={
          source ? [source.viewer, source.project, siteUrl || name].join(" · ") : computer?.name
        }
        onBack={back}
      />
      {!draft && !creating ? (
        <PaneLoading
          label={`Checking ${name}`}
          problem={problem}
          onRetry={() => void read(first)}
        />
      ) : (
        <FormBody
          contentStyle={{ paddingTop: 14, paddingBottom: 18, gap: 16 }}
          footClassName="px-3"
          foot={
            <>
              {problem ? <Notice tone="error" message={problem} /> : null}
              <ButtonPair>
                <Button
                  size="lg"
                  variant="quiet"
                  label={review ? "Back" : spent ? "Close" : "Cancel"}
                  disabled={doing === "save"}
                  onPress={back}
                />
                {!draft ? (
                  <Button
                    size="lg"
                    variant="primary"
                    label={linear ? "Find team" : "Find project"}
                    busy={Boolean(doing)}
                    disabled={!validExternalKey(key)}
                    onPress={() => void read({ kind: "create", key: key.trim().toUpperCase() })}
                  />
                ) : review ? (
                  <Button
                    size="lg"
                    variant="primary"
                    label={creating ? "Create issue" : "Save changes"}
                    busy={doing === "save"}
                    disabled={!valid || tooLong || spent}
                    onPress={save}
                  />
                ) : spent ? null : (
                  <Button
                    size="lg"
                    variant="primary"
                    label="Review changes"
                    disabled={!valid || tooLong}
                    onPress={() => setReview(true)}
                  />
                )}
              </ButtonPair>
            </>
          }
        >
          {!draft || !source ? (
            <View className="px-3">
              <Field
                autoFocus
                label={linear ? "Team key" : "Project key"}
                hint="Choose the destination for your new issue."
                placeholder={linear ? "DEV" : "PROJ"}
                maxLength={64}
                autoCapitalize="characters"
                autoCorrect={false}
                value={key}
                onChangeText={setKey}
              />
            </View>
          ) : review ? (
            <View className="gap-3 px-4">
              <Text weight="medium">
                {creating
                  ? `Create an issue in ${name}?`
                  : `Save changes to ${draft.target.key} in ${name}?`}
              </Text>
              {type ? <Text>{type.name}</Text> : null}
              {transition && workflow ? (
                <Text weight="medium">{`${workflow.name} → ${transition.to}${transition.to === transition.name ? "" : ` (${transition.name})`}`}</Text>
              ) : null}
              <Text selectable>{draft.title.trim()}</Text>
              {draft.priority === null ? null : (
                <Text size="meta">{externalPriorities[draft.priority]}</Text>
              )}
              {draft.description === source.description ? null : (
                <Text selectable>{draft.description || "Remove the description"}</Text>
              )}
              {creating ? null : (
                <Text size="meta" tone="muted">
                  {jiraMove
                    ? "Only the status will change."
                    : "Only changed fields will be updated."}
                </Text>
              )}
            </View>
          ) : (
            <>
              {workflow || source.types.length || draft.priority !== null ? (
                <RowGroup note={workflow && !linear ? externalIssueWords.statusApart : undefined}>
                  {workflow ? (
                    <GroupRow
                      acts
                      label="Status"
                      value={transition ? transitionLabel(transition) : workflow.name}
                      disabled={spent || (!linear && fieldsChanged) || !workflow.options.length}
                      onPress={() => choose("status")}
                    />
                  ) : null}
                  {source.types.length ? (
                    <GroupRow
                      acts
                      label="Issue type"
                      value={type?.name ?? "Choose an issue type"}
                      disabled={spent}
                      onPress={() => choose("type")}
                    />
                  ) : null}
                  {draft.priority === null ? null : (
                    <GroupRow
                      acts
                      label="Priority"
                      value={externalPriorities[draft.priority]}
                      disabled={spent}
                      onPress={() => choose("priority")}
                    />
                  )}
                </RowGroup>
              ) : null}
              <View className="gap-4 px-3">
                <Field
                  label="Title"
                  maxLength={EXTERNAL_TITLE_LIMIT}
                  editable={!spent && !jiraMove}
                  value={draft.title}
                  onChangeText={(text) => edit({ title: text.replace(/[\r\n]+/g, " ") })}
                />
                {draft.description === null ? (
                  <Text size="meta" tone="muted" className="px-1">
                    {externalIssueWords.richText}
                  </Text>
                ) : (
                  <Field
                    label="Description"
                    multiline
                    maxLength={32000}
                    editable={!spent && !jiraMove}
                    value={draft.description}
                    onChangeText={(description) => edit({ description })}
                    error={
                      oversized ? externalIssueWords.oversized : tooLong ? tooLongToSend : undefined
                    }
                    className="min-h-32"
                  />
                )}
              </View>
            </>
          )}
        </FormBody>
      )}
      <ActionSheet
        open={open}
        onClose={() => setOpen(false)}
        label={choosing === "status" ? "Status" : choosing === "type" ? "Issue type" : "Priority"}
        rows={rows}
      />
    </View>
  );
}
