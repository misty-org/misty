import { Button, ButtonPair, ChatRow, ChoiceGroup, Field, FileKindMark, FormBody, IconButton, Notice, PageHeader, PropertyChip, RowGroup, SectionHeading, SwitchRow, Text } from "@misty/ui-native";
import type { RenamePreview } from "@misty/work/files/rename_names";
import { dateOptions, letterOptions, noSteps, places, stepsOf, type At, type RenameRule, type StepsForm } from "@misty/work/files/rename_steps";
import { useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { RotateCcw } from "lucide-react-native";
import { useEffect, useMemo, useRef, useState } from "react";
import { View } from "react-native";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { isComputer } from "./computer_source";
import { addNote } from "./copy_list";
import { NameSheet } from "./FileSheets";
import { countText, markOf } from "./file_words";
import type { OpenPlace, PhoneFile } from "./source";
import { previewNames, renameAll } from "./tools/rename_many";
import { asProblem } from "./use_folder";
import { WithPlace } from "./WithPlace";

/** Gives many files new names at once, by a rule. */
export function RenameScreen() {
  const { placeId, files } = useRoute<RouteProp<Pages, "FilesRename">>().params;
  return <WithPlace placeId={placeId} title="Rename">{(at) => <Rename at={at} files={files} />}</WithPlace>;
}

/** One of a few values, as chips that wrap. */
function Chips({ label, value, options, onChange }: { label: string; value: string; options: readonly { value: string; label: string }[]; onChange: (value: string) => void }) {
  return (
    <View className="gap-1.5">
      <Text size="meta" tone="muted" weight="medium" className="px-1">{label}</Text>
      <View className="flex-row flex-wrap gap-1.5">
        {options.map((option) => (
          <PropertyChip key={option.value} label={label} value={option.label} selected={option.value === value} onPress={() => onChange(option.value)} />
        ))}
      </View>
    </View>
  );
}

const plain = { autoCapitalize: "none", autoCorrect: false, spellCheck: false } as const;
/** More rows than this say nothing new and make typing slow. */
const mostShown = 100;

function Rename({ at: { place, source }, files }: { at: OpenPlace; files: readonly PhoneFile[] }) {
  const navigation = useNavigation<PagesNavigation>();
  const [kind, setKind] = useState<RenameRule["kind"]>("steps");
  const [form, setForm] = useState(noSteps);
  const [base, setBase] = useState("");
  const [start, setStart] = useState("1");
  const [where, setWhere] = useState<At>("after");
  const [typed, setTyped] = useState<Record<string, string>>({});
  const [typing, setTyping] = useState<{ file: PhoneFile; name: string }>();
  const [open, setOpen] = useState(false);
  const [seen, setSeen] = useState<{ rule: RenameRule; rows: RenamePreview[] }>();
  const [problem, setProblem] = useState<string>();
  const [busy, setBusy] = useState(false);
  const held = useRef(new Map<string, string[]>());
  const set = (change: Partial<StepsForm>) => setForm({ ...form, ...change });
  const rule = useMemo(
    (): RenameRule =>
      kind === "format"
        ? { kind, base, start: Math.max(0, Number.parseInt(start, 10) || 0), at: where }
        : { kind: "steps", steps: stepsOf(form), typed: Object.entries(typed).map(([path, name]) => ({ path, name })) },
    [base, form, kind, start, typed, where],
  );
  useEffect(() => {
    let wanted = true;
    const timer = setTimeout(() => {
      previewNames({ place, source }, files, rule, held.current).then(
        (rows) => {
          if (!wanted) return;
          setSeen({ rule, rows });
          setProblem(undefined);
        },
        (error: unknown) => wanted && setProblem(asProblem(error).message),
      );
    }, 250);
    return () => {
      wanted = false;
      clearTimeout(timer);
    };
  }, [files, place, rule, source]);
  const rows = seen?.rows ?? [];
  const changes = rows.filter(({ from, to, clash }) => !clash && from !== to).length;
  const ready = seen?.rule === rule && changes > 0;
  const apply = async () => {
    if (!seen) return;
    setBusy(true);
    setProblem(undefined);
    try {
      const trouble = await renameAll({ place, source }, files, rule, seen.rows);
      // Some have their new names by now, so this list isn't about them any more.
      if (trouble) addNote(`Renamed some of ${countText(files.length)}`, trouble, place.id);
      if (navigation.isFocused()) navigation.goBack();
    } catch (error) {
      setProblem(asProblem(error).message);
    } finally {
      setBusy(false);
    }
  };
  // Only a computer knows when a file was made or a picture taken.
  const dates = isComputer(source) ? dateOptions : dateOptions.filter(({ value }) => value === "none" || value === "modified");
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={`Rename ${countText(files.length)}`} line={place.name} onBack={busy ? undefined : navigation.goBack} />
      <FormBody
        footClassName="border-t-[0.5px] border-charcoal-border px-3"
        foot={
          <>
            {problem ? <Text size="meta" tone="danger" className="px-1">{problem}</Text> : null}
            <ButtonPair>
              <Button size="lg" variant="quiet" label="Cancel" disabled={busy} onPress={navigation.goBack} />
              <Button size="lg" variant="primary" label={ready ? `Rename ${changes.toLocaleString()}` : "Rename"} busy={busy} disabled={!ready} onPress={() => void apply()} />
            </ButtonPair>
          </>
        }
      >
        <View className="gap-4 px-3 pt-3 pb-4">
          <ChoiceGroup label="How to rename" value={kind} options={[{ value: "steps", label: "Change names" }, { value: "format", label: "Name and number" }]} onChange={setKind} />
          {kind === "format" ? (
            <>
              <Field {...plain} label="Name" value={base} onChangeText={setBase} />
              <Field label="Start numbers at" inputMode="numeric" value={start} onChangeText={setStart} />
              <Chips label="Number" value={where} options={places} onChange={(next) => setWhere(next as At)} />
            </>
          ) : (
            <>
              <Field {...plain} label="Find" value={form.find} onChangeText={(find) => set({ find })} />
              <Field {...plain} label="Replace with" value={form.replace} onChangeText={(replace) => set({ replace })} />
              <View className="-mx-3">
                <RowGroup>
                  <SwitchRow label="Match capital letters" on={form.matchCase} onChange={(matchCase) => set({ matchCase })} />
                  <SwitchRow label="Use a pattern" on={form.pattern} onChange={(pattern) => set({ pattern })} />
                </RowGroup>
              </View>
              <Chips label="Letters" value={form.letters} options={letterOptions} onChange={(letters) => set({ letters: letters as StepsForm["letters"] })} />
              <Field {...plain} label="Text before" value={form.prefix} onChangeText={(prefix) => set({ prefix })} />
              <Field {...plain} label="Text after" value={form.suffix} onChangeText={(suffix) => set({ suffix })} />
              <Chips label="Date" value={form.date} options={dates} onChange={(date) => set({ date: date as StepsForm["date"] })} />
              {form.date === "none" ? null : <Chips label="Where the date goes" value={form.dateAt} options={places} onChange={(next) => set({ dateAt: next as At })} />}
              <View className="-mx-3">
                <RowGroup>
                  <SwitchRow label="Number the names" on={form.numbered} onChange={(numbered) => set({ numbered })} />
                </RowGroup>
              </View>
              {form.numbered ? (
                <>
                  <Field label="Start numbers at" inputMode="numeric" value={form.start} onChangeText={(next) => set({ start: next })} />
                  <Field label="Count up by" inputMode="numeric" value={form.step} onChangeText={(step) => set({ step })} />
                  <Field label="Digits" hint="3 makes 1 into 001." inputMode="numeric" value={form.digits} onChangeText={(digits) => set({ digits })} />
                  <Chips label="Where the number goes" value={form.numberAt} options={places} onChange={(next) => set({ numberAt: next as At })} />
                </>
              ) : null}
            </>
          )}
        </View>
        <SectionHeading title="New names" />
        {rows.slice(0, mostShown).map((row, index) => {
          const file = files[index]!;
          return (
            <ChatRow
              key={file.path}
              face={<FileKindMark kind={markOf(file)} />}
              name={row.to || row.from}
              line={row.clash ? `${row.problem ?? "This name is taken"}: stays as it is` : row.from === row.to ? "Stays as it is" : `Now ${row.from}`}
              hint={kind === "steps" ? "opens a field for a name of its own" : undefined}
              end={
                kind === "steps" && file.path in typed ? (
                  <IconButton
                    label={`Undo the name typed for ${row.from}`}
                    icon={RotateCcw}
                    onPress={() => setTyped(Object.fromEntries(Object.entries(typed).filter(([path]) => path !== file.path)))}
                  />
                ) : undefined
              }
              onPress={
                kind === "steps"
                  ? () => {
                      setTyping({ file, name: row.to || row.from });
                      setOpen(true);
                    }
                  : undefined
              }
            />
          );
        })}
        {rows.length > mostShown ? <Notice className="mx-3 my-2" message={`And ${countText(rows.length - mostShown)} more by the same rule.`} /> : null}
      </FormBody>
      {typing ? (
        <NameSheet
          key={`${typing.file.path} ${open}`}
          open={open}
          onClose={() => setOpen(false)}
          title="Type a name"
          confirm="Use it"
          name={typing.name}
          folder={typing.file.folder}
          onName={async (name) => setTyped({ ...typed, [typing.file.path]: name })}
        />
      ) : null}
    </View>
  );
}
