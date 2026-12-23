import { withSaved } from "@misty/work/tasks/project_setup";
import { fieldFrom, fieldKindNames, fieldProblem, fieldWords, isChoice, kindsFor, optionLines, type FieldDraft } from "@misty/work/tasks/task_fields";
import { shortNameLimit, type ProjectField, type SpaceProject } from "@misty/work/tasks/task_types";
import { ActionSheet, BottomSheet, Button, ButtonPair, EmptyState, Field, FormBody, GroupRow, Notice, RowGroup, SectionHeading, SwitchRow } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useState } from "react";
import { View } from "react-native";
import type { Pages } from "@/shell/pages";
import { FieldChoices } from "@/tasks/fields/FieldChoices";
import { ProjectPage, useProjectChanges } from "./ProjectPage";

/** Makes a field of a project's tasks, or changes one. */
export function ProjectFieldScreen({ route, navigation }: NativeStackScreenProps<Pages, "ProjectField">) {
  const { id, fieldId } = route.params;
  return (
    <ProjectPage id={id} title={fieldId ? "Edit field" : "New field"} onBack={navigation.goBack}>
      {(project, setup) => {
        const field = setup?.fields.find((item) => item.id === fieldId);
        return fieldId && !field ? <EmptyState title="This field was deleted" /> : <FieldForm project={project} fields={setup?.fields ?? []} start={field} onDone={navigation.goBack} />;
      }}
    </ProjectPage>
  );
}

function FieldForm({ project, fields, start, onDone }: { project: SpaceProject; fields: ProjectField[]; start?: ProjectField; onDone: () => void }) {
  const [draft, setDraft] = useState<FieldDraft>({ name: start?.name ?? "", kind: start?.kind ?? "text", options: (start?.options ?? []).join("\n"), hidden: start?.hidden_options ?? [], required: start?.required ?? false, fallback: start?.default_value ?? "" });
  const [wrong, setWrong] = useState<string>();
  const [picking, setPicking] = useState<"kind" | "default">();
  const { doing, problem, arrange } = useProjectChanges();
  const edit = (next: Partial<FieldDraft>) => {
    setDraft((now) => ({ ...now, ...next }));
    setWrong(undefined);
  };
  const choice = isChoice(draft.kind);
  const kinds = kindsFor(start);
  const asField: ProjectField = { ...fieldFrom(draft, start), id: start?.id ?? "", name: "Default", required: false, position: 0 };
  const save = () => {
    const missing = fieldProblem(draft);
    setWrong(missing);
    if (missing) return;
    void arrange("save", project, { fields: withSaved(fields, { ...fieldFrom(draft, start), position: start?.position ?? fields.length }) }).then((worked) => worked && onDone());
  };
  const wrote = wrong ?? problem;
  return (
    <>
      <FormBody
        contentStyle={{ paddingTop: 14, paddingBottom: 18, gap: 16 }}
        footClassName="px-3"
        foot={
          <>
            {wrote ? <Notice tone="error" message={wrote} /> : null}
            <ButtonPair>
              <Button size="lg" variant="quiet" label="Cancel" disabled={Boolean(doing)} onPress={onDone} />
              <Button size="lg" variant="primary" label="Save" busy={Boolean(doing)} disabled={!draft.name.trim()} onPress={save} />
            </ButtonPair>
          </>
        }
      >
        <View className="px-3"><Field autoFocus={!start} label="Name" value={draft.name} onChangeText={(name) => edit({ name })} maxLength={shortNameLimit} /></View>
        <RowGroup>
          <GroupRow label="Type" value={fieldKindNames[draft.kind]} acts disabled={kinds.length < 2} onPress={kinds.length < 2 ? undefined : () => setPicking("kind")} />
        </RowGroup>
        {choice ? <View className="px-3"><Field multiline label="Options, one a line" value={draft.options} onChangeText={(options) => edit({ options })} /></View> : null}
        {choice && start && optionLines(draft.options).length ? (
          <View>
            <SectionHeading title="Offered" />
            <RowGroup note="An option that isn’t offered stays on the tasks that have it.">
              {optionLines(draft.options).map((option) => (
                <SwitchRow key={option} label={option} on={!draft.hidden.includes(option)} onChange={(on) => edit({ hidden: on ? draft.hidden.filter((item) => item !== option) : [...draft.hidden, option] })} />
              ))}
            </RowGroup>
          </View>
        ) : null}
        <RowGroup note={draft.required ? "Tasks without a value are given the default." : undefined}>
          <GroupRow label="Default" value={fieldWords(asField, draft.fallback) || "None"} acts onPress={() => setPicking("default")} />
          <SwitchRow label="Required" on={draft.required} onChange={(required) => edit({ required })} />
        </RowGroup>
      </FormBody>
      <ActionSheet open={picking === "kind"} onClose={() => setPicking(undefined)} label="Type" rows={kinds.map((kind) => ({ label: fieldKindNames[kind], selected: kind === draft.kind, onPress: () => edit({ kind, fallback: "" }) }))} />
      <BottomSheet
        open={picking === "default"}
        onClose={() => setPicking(undefined)}
        title="Default"
        footer={
          <ButtonPair className="px-3 pt-2">
            <Button size="lg" variant="quiet" label="Clear" disabled={!draft.fallback} onPress={() => { edit({ fallback: "" }); setPicking(undefined); }} />
            <Button size="lg" variant="secondary" label={draft.kind === "multiselect" ? "Done" : "Cancel"} onPress={() => setPicking(undefined)} />
          </ButtonPair>
        }
      >
        <FieldChoices field={asField} value={draft.fallback} onChange={(fallback) => edit({ fallback })} onPick={(fallback) => { edit({ fallback }); setPicking(undefined); }} />
      </BottomSheet>
    </>
  );
}
