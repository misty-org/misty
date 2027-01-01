import {
  addedColumn,
  changedColumn,
  columnKinds,
  columnNameLimit,
  fewestColumns,
  movedColumn,
  type ColumnDraft,
} from "@misty/core/tasks/teamColumns";
import { fieldKindNames, orderedFields } from "@misty/core/tasks/taskFields";
import { defaultColumns, type TeamSetup, type SpaceTeam } from "@misty/core/tasks/taskTypes";
import {
  ActionSheet,
  afterSheet,
  ConfirmSheet,
  GroupRow,
  IconButton,
  Notice,
  RowGroup,
  SectionHeading,
  TaskStatusMark,
  taskStatusName,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  ArrowDown,
  ArrowUp,
  CircleDot,
  Download,
  LayoutTemplate,
  Pencil,
  Plus,
  SlidersHorizontal,
  Trash2,
  Upload,
} from "lucide-react-native";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import type { Pages } from "@/app/shell/pages";
import { NameSheet } from "@/app/shell/NameSheet";
import { TeamPage, saveSetup, useTeamChanges } from "./TeamPage";
import { exportTasks, importTasks } from "./transfer";

/** The columns a team's tasks move through, the fields they have, and the templates they start from. */
export function TeamWorkflowScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "TeamWorkflow">) {
  const { id } = route.params;
  const changes = useTeamChanges();
  return (
    <TeamPage id={id} title="Workflow" onBack={navigation.goBack} problem={changes.problem}>
      {(team, setup) => (
        <Workflow team={team} setup={setup} changes={changes} navigation={navigation} />
      )}
    </TeamPage>
  );
}

function Workflow({
  team,
  setup,
  changes,
  navigation,
}: { team: SpaceTeam; setup?: TeamSetup; changes: ReturnType<typeof useTeamChanges> } & Pick<
  NativeStackScreenProps<Pages, "TeamWorkflow">,
  "navigation"
>) {
  const { bottom } = useSafeAreaInsets();
  const { doing, run, arrange } = changes;
  const manage = team.can_manage;
  const { id } = team;
  const columns: ColumnDraft[] = (setup?.columns ?? defaultColumns).map((column) => ({
    id: column.id,
    name: column.name,
    kind: column.kind,
  }));
  const fields = setup?.fields ?? [];
  const templates = setup?.templates ?? [];
  const [held, setHeld] = useState<{ at: number; step?: "menu" | "name" | "kind" }>({ at: 0 });
  const [dropping, setDropping] = useState<{
    kind: "field" | "template";
    id: string;
    name: string;
    open: boolean;
  }>();
  const [said, setSaid] = useState<string>();
  const column = columns[held.at];
  const save = (next: ColumnDraft[]) => void arrange("columns", team, { columns: next });
  const step = (next?: "menu" | "name" | "kind") => setHeld({ at: held.at, step: next });
  const add = (label: string, onPress: () => void) =>
    manage ? (
      <IconButton label={label} icon={Plus} disabled={Boolean(doing)} onPress={onPress} />
    ) : undefined;
  const move = (kind: "exporting" | "importing", work: () => Promise<string | undefined>) => {
    setSaid(undefined);
    void run(kind, async () => setSaid(await work()));
  };
  return (
    <>
      <ScrollView
        className="flex-1"
        contentContainerClassName="gap-3 pt-1"
        contentContainerStyle={{ paddingBottom: bottom + 18 }}
      >
        <View>
          <SectionHeading
            title="Columns"
            end={add("Add column", () => save(addedColumn(columns)))}
          />
          <RowGroup>
            {columns.map((item, at) => (
              <GroupRow
                key={item.id || at}
                face={<TaskStatusMark status={item.kind} bare />}
                label={item.name}
                line={`Counts as ${taskStatusName(item.kind).toLowerCase()}`}
                acts
                onPress={manage ? () => setHeld({ at, step: "menu" }) : undefined}
              />
            ))}
          </RowGroup>
        </View>
        <View>
          <SectionHeading
            title="Fields"
            end={add("New field", () => navigation.navigate("TeamField", { id }))}
          />
          {fields.length ? (
            <RowGroup>
              {orderedFields(fields).map((field) => (
                <GroupRow
                  key={field.id}
                  icon={SlidersHorizontal}
                  label={field.name}
                  line={`${fieldKindNames[field.kind]}${field.required ? ", required" : ""}`}
                  onPress={
                    manage
                      ? () => navigation.navigate("TeamField", { id, fieldId: field.id })
                      : undefined
                  }
                  end={
                    manage ? (
                      <IconButton
                        label={`Delete ${field.name}`}
                        icon={Trash2}
                        onPress={() =>
                          setDropping({ kind: "field", id: field.id, name: field.name, open: true })
                        }
                      />
                    ) : undefined
                  }
                />
              ))}
            </RowGroup>
          ) : (
            <Text tone="muted" className="px-4 py-1">
              No fields yet
            </Text>
          )}
        </View>
        <View>
          <SectionHeading
            title="Templates"
            end={add("New template", () => navigation.navigate("TeamTemplate", { id }))}
          />
          {templates.length ? (
            <RowGroup>
              {templates.map((template) => (
                <GroupRow
                  key={template.id}
                  icon={LayoutTemplate}
                  label={template.name}
                  line={template.title || undefined}
                  onPress={
                    manage
                      ? () => navigation.navigate("TeamTemplate", { id, templateId: template.id })
                      : undefined
                  }
                  end={
                    manage ? (
                      <IconButton
                        label={`Delete ${template.name}`}
                        icon={Trash2}
                        onPress={() =>
                          setDropping({
                            kind: "template",
                            id: template.id,
                            name: template.name,
                            open: true,
                          })
                        }
                      />
                    ) : undefined
                  }
                />
              ))}
            </RowGroup>
          ) : (
            <Text tone="muted" className="px-4 py-1">
              No templates yet
            </Text>
          )}
        </View>
        <View>
          <SectionHeading title="Tasks" />
          {said ? <Notice message={said} className="mx-3 mb-2" /> : null}
          <RowGroup>
            <GroupRow
              icon={Download}
              label="Export tasks"
              line="Every task in this team, as a JSON file."
              acts
              busy={doing === "exporting"}
              disabled={Boolean(doing)}
              onPress={() => move("exporting", () => exportTasks(team))}
            />
            {manage ? (
              <GroupRow
                icon={Upload}
                label="Import tasks"
                line="Tasks from a JSON file, such as one exported from here."
                acts
                busy={doing === "importing"}
                disabled={Boolean(doing)}
                onPress={() => move("importing", () => importTasks(team))}
              />
            ) : null}
          </RowGroup>
        </View>
      </ScrollView>
      <ActionSheet
        open={held.step === "menu"}
        onClose={() => step()}
        label={column?.name ?? "Column"}
        rows={[
          { label: "Rename", icon: Pencil, onPress: () => afterSheet(() => step("name")) },
          {
            label: "What it counts as",
            icon: CircleDot,
            onPress: () => afterSheet(() => step("kind")),
          },
          ...(held.at > 0
            ? [
                {
                  label: "Move up",
                  icon: ArrowUp,
                  onPress: () => save(movedColumn(columns, held.at, -1)),
                },
              ]
            : []),
          ...(held.at < columns.length - 1
            ? [
                {
                  label: "Move down",
                  icon: ArrowDown,
                  onPress: () => save(movedColumn(columns, held.at, 1)),
                },
              ]
            : []),
          ...(columns.length > fewestColumns
            ? [
                {
                  label: "Remove column",
                  icon: Trash2,
                  danger: true,
                  onPress: () => save(columns.filter((_, at) => at !== held.at)),
                },
              ]
            : []),
        ]}
      />
      <ActionSheet
        open={held.step === "kind"}
        onClose={() => step()}
        label="What it counts as"
        rows={columnKinds.map((kind) => ({
          label: taskStatusName(kind),
          selected: kind === column?.kind,
          onPress: () => save(changedColumn(columns, held.at, { kind })),
        }))}
      />
      <NameSheet
        open={held.step === "name"}
        onClose={() => step()}
        title="Rename column"
        start={column?.name}
        confirm="Rename"
        limit={columnNameLimit}
        onConfirm={(name) =>
          saveSetup(team, { columns: changedColumn(columns, held.at, { name }) })
        }
      />
      <ConfirmSheet
        open={Boolean(dropping?.open)}
        onClose={() => setDropping((now) => now && { ...now, open: false })}
        title={`Delete ${dropping?.name ?? ""}?`}
        body={
          dropping?.kind === "field"
            ? "What tasks have in it goes too."
            : "Tasks already made from it stay as they are."
        }
        confirm="Delete"
        danger
        onConfirm={() =>
          saveSetup(
            team,
            dropping?.kind === "field"
              ? { fields: fields.filter((item) => item.id !== dropping.id) }
              : { templates: templates.filter((item) => item.id !== dropping?.id) },
          )
        }
      />
    </>
  );
}
