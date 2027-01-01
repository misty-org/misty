import { guideQuestion, sameDiff } from "@misty/core/git/fileReview";
import { canGuide } from "@misty/core/git/sourceDrafts";
import {
  excerptRows,
  fileTour,
  firstChange,
  guideRows,
  noteMarker,
  parseGuide,
  stopFilePaths,
  type GuideExcerpt,
  type GuideFile,
  type GuideRow,
  type GuideStop,
} from "@misty-ui/shared/review";
import {
  ActionSheet,
  BottomSheet,
  Button,
  ButtonPair,
  ChangeCount,
  EmptyState,
  Field,
  GroupRow,
  IconButton,
  Notice,
  PageHeader,
  PaneLoading,
  RowGroup,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  ChevronDown,
  ChevronUp,
  ClipboardPaste,
  Ellipsis,
  FilePenLine,
  ListOrdered,
} from "lucide-react-native";
import { useMemo, useRef, useState } from "react";
import { ScrollView, View, type ScrollViewInstance } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { askAgent, AskAgentSheet } from "@/features/build/AskAgent";
import { useDoing } from "@/state/asked";
import { reasonOf } from "@/state/reason";
import type { Pages } from "@/app/shell/pages";
import { forgeAt, setGuide, useReview } from "./reviewStore";
import { askForDraft } from "./sourceDraft";

/** Walks through a pull request a stop at a time: file by file, or in the order an agent explained it. */
export function GuidedReviewScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "GuidedReview">) {
  const { workspaceId, pull } = route.params;
  const { place, review, problem: unread, refresh } = useReview(workspaceId, pull);
  const diff = review?.diff;
  const guide = review?.guide;
  const [ordered, setOrdered] = useState(true);
  const byAgent = Boolean(guide) && ordered;
  const files = useMemo(() => diff?.files ?? [], [diff]);
  const byPath = useMemo(() => new Map(files.map((file) => [file.path, file])), [files]);
  const stops = useMemo(
    () => (byAgent && guide ? guide : fileTour(files)),
    [byAgent, files, guide],
  );
  const [position, setPosition] = useState(0);
  const [seen, setSeen] = useState<ReadonlySet<number>>(new Set());
  const [sheet, setSheet] = useState<"menu" | "stops" | "paste">();
  const { doing, problem, run } = useDoing();
  const { bottom } = useSafeAreaInsets();
  const page = useRef<ScrollViewInstance>(null);
  const stop = stops[position];
  const close = () => setSheet(undefined);
  const go = (next: number) => {
    if (next > position) setSeen(new Set(seen).add(position));
    setPosition(next);
    page.current?.scrollTo({ y: 0, animated: false });
  };
  const order = (agent: boolean) => {
    setOrdered(agent);
    setPosition(0);
    setSeen(new Set());
  };
  const openFile = (path: string) =>
    navigation.navigate("Diff", {
      workspaceId,
      path,
      source: { kind: "pull", number: pull.number },
      pull,
    });
  const context = { kind: "guide", number: pull.number, sha: pull.headSha } as const;
  // The agent reads the checkout itself, so the diff it is asked about has to be the one shown here.
  const ask = (question: string) =>
    void run("ask", async () => {
      if (!place || !diff) return;
      const latest = await forgeAt(place.folder).pullRequestDiff("", pull.number);
      if (!sameDiff(latest, diff))
        throw new Error("The diff changed. Refresh the review and try again.");
      askAgent(workspaceId, guideQuestion(pull.number, pull.headSha, question));
    });
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={byAgent ? "Agent review guide" : "Guided review"}
        line={
          stop ? `#${pull.number} · Stop ${position + 1} of ${stops.length}` : `#${pull.number}`
        }
        onBack={navigation.goBack}
        onPress={stop ? () => setSheet("stops") : undefined}
        actions={
          <>
            <IconButton
              label="Previous stop"
              icon={ChevronUp}
              disabled={!position}
              onPress={() => go(position - 1)}
            />
            <IconButton
              label="Next stop"
              icon={ChevronDown}
              disabled={position + 1 >= stops.length}
              onPress={() => go(position + 1)}
            />
            <IconButton label="More" icon={Ellipsis} onPress={() => setSheet("menu")} />
          </>
        }
      />
      {problem ? <Notice tone="error" message={problem} className="m-3" /> : null}
      {!diff ? (
        <PaneLoading label="Reading the changes" problem={unread} onRetry={() => void refresh()} />
      ) : !stop ? (
        <EmptyState title="No changed files in this pull request" />
      ) : (
        <>
          <ScrollView ref={page} className="flex-1" contentContainerClassName="gap-4 p-4">
            <Stop
              key={position}
              stop={stop}
              files={byPath}
              onFile={openFile}
              onAsk={doing ? undefined : ask}
            />
          </ScrollView>
          <View
            style={{ paddingBottom: Math.max(bottom, 9) }}
            className="border-t-[0.5px] border-charcoal-border px-3 pt-2"
          >
            <ButtonPair>
              <Button
                size="lg"
                variant="quiet"
                label="Back to pull request"
                onPress={navigation.goBack}
              />
              {position + 1 < stops.length ? (
                <Button
                  size="lg"
                  variant="primary"
                  label="Continue"
                  onPress={() => go(position + 1)}
                />
              ) : (
                <Button size="lg" variant="primary" label="Finish" onPress={navigation.goBack} />
              )}
            </ButtonPair>
          </View>
        </>
      )}
      <ActionSheet
        open={sheet === "menu"}
        onClose={close}
        label="Guided review"
        rows={[
          ...(canGuide(context)
            ? [
                {
                  label: "Prepare review guide",
                  icon: FilePenLine,
                  onPress: () => void run("guide", () => askForDraft(workspaceId, context)),
                },
              ]
            : []),
          ...(diff
            ? [{ label: "Use agent guide", icon: ClipboardPaste, onPress: () => setSheet("paste") }]
            : []),
          ...(guide
            ? [
                {
                  label: byAgent ? "File order" : "Agent order",
                  icon: ListOrdered,
                  onPress: () => order(!byAgent),
                },
              ]
            : []),
        ]}
      />
      <ActionSheet
        open={sheet === "stops"}
        onClose={close}
        label="Review stops"
        rows={stops.map((each, index) => {
          const paths = stopFilePaths(each);
          return {
            label: `${index + 1}. ${each.title}`,
            detail: seen.has(index)
              ? "Seen"
              : byAgent && paths.length > 1
                ? `${paths.length} files`
                : undefined,
            selected: index === position,
            onPress: () => go(index),
          };
        })}
      />
      <GuideSheet
        open={sheet === "paste"}
        onClose={close}
        reference={{ number: pull.number, headSha: pull.headSha }}
        files={files}
        onUse={(found) => {
          if (!place) return;
          setGuide(place, found);
          order(true);
        }}
      />
      <AskAgentSheet />
    </View>
  );
}

/** Reads the guide an agent wrote, and shows it before it is used. The code in it only ever comes from the open diff. */
function GuideSheet({
  open,
  onClose,
  reference,
  files,
  onUse,
}: {
  open: boolean;
  onClose: () => void;
  reference: { number: number; headSha: string };
  files: readonly GuideFile[];
  onUse: (stops: GuideStop[]) => void;
}) {
  const [reply, setReply] = useState("");
  const [problem, setProblem] = useState<string>();
  const [found, setFound] = useState<GuideStop[]>();
  const look = () => {
    try {
      setFound(parseGuide(reply, reference, files));
      setProblem(undefined);
    } catch (error) {
      setProblem(
        error instanceof SyntaxError ? "Paste the complete guide as JSON." : reasonOf(error),
      );
    }
  };
  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title="Use agent guide"
      footer={
        <ButtonPair className="px-3 pt-4">
          <Button size="lg" variant="quiet" label="Cancel" onPress={onClose} />
          {found ? (
            <Button
              size="lg"
              variant="primary"
              label="Use guide"
              onPress={() => {
                onUse(found);
                onClose();
              }}
            />
          ) : (
            <Button
              size="lg"
              variant="primary"
              label="Preview guide"
              disabled={!reply.trim()}
              onPress={look}
            />
          )}
        </ButtonPair>
      }
    >
      <View className="gap-4 px-3">
        <Text
          size="meta"
          tone="muted"
          className="px-1"
        >{`Paste an agent’s guide for #${reference.number} at ${reference.headSha.slice(0, 10)}, and look it over before you use it. The code it shows comes only from the open diff.`}</Text>
        <Field
          label="The agent’s reply"
          multiline
          autoCorrect={false}
          autoCapitalize="none"
          maxLength={65536}
          value={reply}
          onChangeText={(text) => {
            setReply(text);
            setFound(undefined);
            setProblem(undefined);
          }}
          error={problem}
          className="max-h-56 min-h-32"
        />
        {found ? (
          <View className="gap-3 px-1">
            <Text weight="medium">{found.length === 1 ? "1 stop" : `${found.length} stops`}</Text>
            {found.map((stop, index) => (
              <View key={index} className="gap-0.5">
                <Text>{`${index + 1}. ${stop.title}`}</Text>
                <Text size="meta" tone="muted">
                  {stopFilePaths(stop).slice(0, 6).join(", ")}
                </Text>
                {stop.summary ? <Text size="meta">{stop.summary}</Text> : null}
              </View>
            ))}
          </View>
        ) : null}
      </View>
    </BottomSheet>
  );
}

/** How many files of one stop are listed before the rest have to be asked for. */
const filesAtFirst = 30;

function Stop({
  stop,
  files,
  onFile,
  onAsk,
}: {
  stop: GuideStop;
  files: ReadonlyMap<string, GuideFile>;
  onFile: (path: string) => void;
  onAsk?: (question: string) => void;
}) {
  const [limit, setLimit] = useState(filesAtFirst);
  const alone = stop.files.length === 1 && !stop.excerpts.length;
  const code = (path: string, excerpt?: GuideExcerpt, key?: number) => {
    const file = files.get(path);
    return file ? (
      <Code key={key} file={file} excerpt={excerpt} stop={stop} onFile={onFile} />
    ) : null;
  };
  return (
    <>
      <Text selectable size="page" tone="bright" weight="semibold">
        {stop.title}
      </Text>
      {stop.summary ? <Text selectable>{stop.summary}</Text> : null}
      {stop.attention ? (
        <View className="gap-1 border-l-2 border-tone-amber pl-3">
          <Text weight="medium">{stop.attention.label}</Text>
          <Text selectable>{stop.attention.note}</Text>
        </View>
      ) : null}
      {stop.excerpts.map((excerpt, index) => code(excerpt.path, excerpt, index))}
      {stop.notes.map((note, index) => (
        <View key={index} className="gap-0.5">
          <Text weight="medium">{`${noteMarker(index)}. ${note.title}`}</Text>
          <Text size="meta" tone="muted">{`${note.path}, line ${note.line}`}</Text>
          {note.body ? <Text selectable>{note.body}</Text> : null}
        </View>
      ))}
      {alone
        ? stop.files.map(({ path, note }) => (
            <View key={path} className="gap-2">
              {note ? <Text selectable>{note}</Text> : null}
              {code(path)}
            </View>
          ))
        : null}
      {!alone && stop.files.length ? (
        <View className="-mx-4">
          <RowGroup>
            {stop.files.slice(0, limit).map(({ path, note }) => (
              <GroupRow key={path} label={path} line={note} onPress={() => onFile(path)} />
            ))}
          </RowGroup>
          {stop.files.length > limit ? (
            <Button
              variant="quiet"
              label="Show more files"
              className="self-center"
              onPress={() => setLimit(limit + filesAtFirst)}
            />
          ) : null}
        </View>
      ) : null}
      {stop.questions.map((question, index) => (
        <View key={index} className="gap-2 border-t-[0.5px] border-charcoal-border pt-3">
          <Text selectable>{question}</Text>
          <Button
            label="Draft question"
            disabled={!onAsk}
            className="self-end"
            onPress={() => onAsk?.(question)}
          />
        </View>
      ))}
    </>
  );
}

const signs = { addition: "+", deletion: "−", context: " " } as const;
const washes = {
  addition: "bg-tone-added/14",
  deletion: "bg-tone-removed/13",
  context: "",
} as const;
const spoken = { addition: "Added, ", deletion: "Removed, ", context: "" } as const;

/** The lines a stop talks about, with the letters of its notes beside them. */
function Code({
  file,
  excerpt,
  stop,
  onFile,
}: {
  file: GuideFile;
  excerpt?: GuideExcerpt;
  stop: GuideStop;
  onFile: (path: string) => void;
}) {
  const rows = useMemo(() => {
    const all = guideRows(file);
    return excerpt ? excerptRows(all, excerpt) : firstChange(all);
  }, [excerpt, file]);
  // A cited line is never cut off, so a passage that is too long opens as the whole file instead.
  const shows =
    rows.length > 0 && rows.length <= 80 && rows.every((row) => row.text.length <= 4096);
  const lineOf = (row: GuideRow) => (excerpt?.side === "old" ? row.oldLine : row.newLine);
  const markOf = (row: GuideRow) =>
    stop.notes
      .flatMap((note, index) =>
        note.path === file.path && lineOf(row) === note.line ? [noteMarker(index)] : [],
      )
      .join(",");
  return (
    <View className="gap-2">
      {excerpt?.caption ? <Text>{excerpt.caption}</Text> : null}
      <View className="overflow-hidden rounded-xl border-[0.5px] border-charcoal-border-strong bg-charcoal-card">
        <GroupRow
          label={file.path}
          line="Open the file’s changes"
          end={<ChangeCount added={file.added} removed={file.removed} />}
          onPress={() => onFile(file.path)}
        />
        {shows ? (
          <View className="border-t-[0.5px] border-charcoal-border bg-charcoal-bg">
            {rows.map((row, index) => {
              const line = row.newLine ?? row.oldLine;
              const text = row.text.replace(/\r?\n$/, "").replaceAll("\t", "  ");
              return (
                <View
                  key={index}
                  accessible
                  accessibilityLabel={`${spoken[row.kind]}line ${line}: ${text.trim() || "empty"}`}
                  className={`flex-row gap-1.5 px-2 ${washes[row.kind]}`}
                >
                  <Text mono size="micro" tone="waiting" className="w-4 pt-[2px]">
                    {markOf(row)}
                  </Text>
                  <Text
                    mono
                    size="micro"
                    tone="muted"
                    className="min-w-8 pt-[2px] text-right tabular-nums"
                  >
                    {line}
                  </Text>
                  <Text mono size="caption" tone="muted">
                    {signs[row.kind]}
                  </Text>
                  <Text mono size="caption" className="min-w-0 flex-1">
                    {text || " "}
                  </Text>
                </View>
              );
            })}
          </View>
        ) : (
          <Text size="meta" tone="muted" className="px-4 pb-3">
            No short text excerpt. Open the file for its lines.
          </Text>
        )}
      </View>
    </View>
  );
}
