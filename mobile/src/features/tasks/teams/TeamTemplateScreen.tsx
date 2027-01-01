import { withSaved } from "@misty/core/tasks/teamSetup";
import { filledFields, fieldWords, orderedFields } from "@misty/core/tasks/taskFields";
import {
  shortNameLimit,
  type TeamSetup,
  type SpaceTeam,
  type TaskTemplate,
} from "@misty/core/tasks/taskTypes";
import {
  Button,
  ButtonPair,
  EmptyState,
  Field,
  FormBody,
  GroupRow,
  Notice,
  RowGroup,
  taskPriorityName,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useRef, useState } from "react";
import { View, type TextInputInstance } from "react-native";
import type { Pages } from "@/app/shell/pages";
import { TaskFieldSheet, type TaskField } from "@/features/tasks/TaskFieldSheet";
import { useTagsOf } from "@/features/tasks/TaskItem";
import { useWriting } from "@/features/tasks/writing/useWriting";
import { PeopleToMention, WritingBar } from "@/features/tasks/writing/WritingBar";
import { TeamPage, useTeamChanges } from "./TeamPage";

/** Makes something tasks can start from, or changes it. */
export function TeamTemplateScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "TeamTemplate">) {
  const { id, templateId } = route.params;
  return (
    <TeamPage
      id={id}
      title={templateId ? "Edit template" : "New template"}
      onBack={navigation.goBack}
    >
      {(team, setup) => {
        const template = setup?.templates?.find((item) => item.id === templateId);
        return templateId && !template ? (
          <EmptyState title="This template was deleted" />
        ) : (
          <TemplateForm team={team} setup={setup} start={template} onDone={navigation.goBack} />
        );
      }}
    </TeamPage>
  );
}

function TemplateForm({
  team,
  setup,
  start,
  onDone,
}: {
  team: SpaceTeam;
  setup?: TeamSetup;
  start?: TaskTemplate;
  onDone: () => void;
}) {
  const templates = setup?.templates ?? [];
  const [draft, setDraft] = useState<TaskTemplate>(
    start ?? {
      id: "",
      name: "",
      title: "",
      description: "",
      priority: "none",
      label_ids: [],
      fields: {},
      position: templates.length,
    },
  );
  const [field, setField] = useState<TaskField>();
  const { doing, problem, arrange } = useTeamChanges();
  const labels = useTagsOf(draft.label_ids);
  const fields = orderedFields(setup?.fields);
  const edit = (next: Partial<TaskTemplate>) => setDraft((now) => ({ ...now, ...next }));
  const input = useRef<TextInputInstance>(null);
  const [tools, setTools] = useState(false);
  const writing = useWriting(draft.description, (description) => edit({ description }), input);
  const save = () =>
    void arrange("save", team, {
      templates: withSaved(templates, {
        ...draft,
        name: draft.name.trim(),
        title: draft.title.trim(),
        description: draft.description.trim(),
        fields: filledFields(draft.fields, fields),
      }),
    }).then((worked) => worked && onDone());
  return (
    <>
      <FormBody
        contentStyle={{ paddingTop: 14, paddingBottom: 18, gap: 16 }}
        footClassName="px-3"
        foot={
          <>
            {problem ? <Notice tone="error" message={problem} /> : null}
            {tools ? (
              <View className="-mx-3">
                <PeopleToMention writing={writing} spaceId={team.space_id} />
                <WritingBar writing={writing} />
              </View>
            ) : null}
            <ButtonPair>
              <Button
                size="lg"
                variant="quiet"
                label="Cancel"
                disabled={Boolean(doing)}
                onPress={onDone}
              />
              <Button
                size="lg"
                variant="primary"
                label="Save"
                busy={Boolean(doing)}
                disabled={!draft.name.trim()}
                onPress={save}
              />
            </ButtonPair>
          </>
        }
      >
        <View className="gap-3 px-3">
          <Field
            autoFocus={!start}
            onFocus={() => setTools(false)}
            label="Name"
            value={draft.name}
            onChangeText={(name) => edit({ name })}
            placeholder="Bug report"
            maxLength={shortNameLimit}
          />
          <Field
            onFocus={() => setTools(false)}
            label="Task title"
            value={draft.title}
            onChangeText={(title) => edit({ title })}
            maxLength={240}
          />
          <Field
            ref={input}
            multiline
            label="Description"
            value={writing.written.text}
            onChangeText={writing.typed}
            onSelectionChange={({ nativeEvent: { selection } }) =>
              writing.selected(selection.start, selection.end)
            }
            onFocus={() => setTools(true)}
            placeholder="Add a description for tasks made from this template…"
          />
        </View>
        <RowGroup>
          <GroupRow
            label="Priority"
            value={taskPriorityName(draft.priority)}
            acts
            onPress={() => setField("priority")}
          />
          <GroupRow
            label="Labels"
            value={labels.map((label) => label.name).join(", ") || "None"}
            acts
            onPress={() => setField("labels")}
          />
          {fields.map((item) => (
            <GroupRow
              key={item.id}
              label={item.name}
              value={fieldWords(item, draft.fields[item.id]) || "None"}
              acts
              onPress={() => setField(`field:${item.id}`)}
            />
          ))}
        </RowGroup>
      </FormBody>
      <TaskFieldSheet
        field={field}
        task={{
          team_id: team.id,
          status: "todo",
          priority: draft.priority,
          label_ids: draft.label_ids,
          fields: draft.fields,
        }}
        onChange={({ priority, label_ids, fields: given }) =>
          edit({
            priority: priority ?? draft.priority,
            label_ids: label_ids ?? draft.label_ids,
            fields: { ...draft.fields, ...given },
          })
        }
        onMove={() => undefined}
        onClose={() => setField(undefined)}
      />
    </>
  );
}
