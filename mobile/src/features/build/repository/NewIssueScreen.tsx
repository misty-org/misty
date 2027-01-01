import {
  issueMade,
  namesTyped,
  startedIssue,
  type IssueDraft,
  type IssueTemplate,
} from "@misty/core/git/issueDraft";
import {
  ActionSheet,
  Button,
  ButtonPair,
  Field,
  FormBody,
  GroupRow,
  Notice,
  RowGroup,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { LayoutTemplate } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { askWorkspace, useAsked, useDoing } from "@/state/asked";
import type { Pages } from "@/app/shell/pages";
import { AskedPage, useWorkspace } from "./AskedPage";

/** Writes an issue for a workspace's repository. GitHub's templates are offered, and kept to when it asks for one. */
export function NewIssueScreen({ route, navigation }: NativeStackScreenProps<Pages, "NewIssue">) {
  const { workspaceId } = route.params;
  const { computer, where } = useWorkspace(workspaceId);
  const asked = useAsked(computer?.id, "issues.templates", { workspace: workspaceId });
  const [draft, setDraft] = useState<IssueDraft>(startedIssue());
  const [picked, setPicked] = useState<string>();
  const [choosing, setChoosing] = useState(false);
  const [made, setMade] = useState<string>();
  const { doing, problem, run } = useDoing();
  const offered = asked.answer?.offered;
  const template = offered?.templates.find((item) => item.key === picked);
  const required = offered?.blankIssuesEnabled === false;
  const ready = Boolean(draft.title.trim()) && (!required || template);
  const edit = (next: Partial<IssueDraft>) => setDraft((now) => ({ ...now, ...next }));
  const start = (from?: IssueTemplate) => {
    setPicked(from?.key);
    setDraft(startedIssue(from));
  };
  const create = () =>
    void run("create", async () => {
      const { metadataApplied } = await askWorkspace(workspaceId, "issues.create", {
        title: draft.title.trim(),
        body: draft.body.trim(),
        labels: namesTyped(draft.labelText, draft.literal),
        from: offered && {
          revision: offered.revision,
          template: picked ?? null,
          assignees: namesTyped(draft.assigneeText),
        },
      });
      // It is made either way, so a second press can't make another one.
      if (metadataApplied) navigation.goBack();
      else setMade(issueMade(false));
    });
  return (
    <AskedPage
      title="New issue"
      line={where}
      onBack={navigation.goBack}
      label="Reading the templates"
      computer={computer}
      asked={asked}
    >
      {() => (
        <>
          <FormBody
            contentStyle={{ paddingTop: 14, paddingBottom: 18, gap: 16 }}
            footClassName="px-3"
            foot={
              made ? (
                <Button size="lg" variant="primary" label="Done" onPress={navigation.goBack} />
              ) : (
                <>
                  {problem ? <Notice tone="error" message={problem} /> : null}
                  <ButtonPair>
                    <Button
                      size="lg"
                      variant="quiet"
                      label="Cancel"
                      disabled={Boolean(doing)}
                      onPress={navigation.goBack}
                    />
                    <Button
                      size="lg"
                      variant="primary"
                      label="Create issue"
                      busy={Boolean(doing)}
                      disabled={!ready}
                      onPress={create}
                    />
                  </ButtonPair>
                </>
              )
            }
          >
            {made ? <Notice message={made} className="mx-3" /> : null}
            {required && !offered.templates.length ? (
              <Notice
                tone="error"
                message="This repository requires an issue template, but none are available."
                className="mx-3"
              />
            ) : null}
            {offered?.templates.length ? (
              <RowGroup note={template?.about || undefined}>
                <GroupRow
                  icon={LayoutTemplate}
                  label="Template"
                  value={template?.name ?? (required ? "Choose one" : "Blank issue")}
                  onPress={() => setChoosing(true)}
                />
              </RowGroup>
            ) : null}
            <View className="gap-3 px-3">
              <Field
                label="Title"
                placeholder="Issue title"
                value={draft.title}
                onChangeText={(title) => edit({ title })}
                maxLength={256}
              />
              <Field
                multiline
                label="Description"
                placeholder="Describe the issue…"
                value={draft.body}
                onChangeText={(body) => edit({ body })}
                className="min-h-32"
              />
              <Field
                label="Labels (optional)"
                hint={
                  draft.literal.length
                    ? `With ${draft.literal.join(" and ")} from the template.`
                    : "With commas between them."
                }
                placeholder="bug, enhancement"
                value={draft.labelText}
                onChangeText={(labelText) => edit({ labelText })}
                autoCapitalize="none"
              />
              {offered ? (
                <Field
                  label="Assignees (optional)"
                  hint="Usernames, with commas between them."
                  value={draft.assigneeText}
                  onChangeText={(assigneeText) => edit({ assigneeText })}
                  autoCapitalize="none"
                  autoCorrect={false}
                />
              ) : null}
              {offered ? (
                <Text size="meta" tone="muted" className="px-1">
                  Posted as @{offered.viewer}.
                </Text>
              ) : null}
            </View>
          </FormBody>
          <ActionSheet
            open={choosing}
            onClose={() => setChoosing(false)}
            label="Template"
            rows={[
              ...(required
                ? []
                : [{ label: "Blank issue", selected: !template, onPress: () => start() }]),
              ...(offered?.templates ?? []).map((item) => ({
                label: item.name,
                detail: item.about || undefined,
                selected: item.key === picked,
                onPress: () => start(item),
              })),
            ]}
          />
        </>
      )}
    </AskedPage>
  );
}
