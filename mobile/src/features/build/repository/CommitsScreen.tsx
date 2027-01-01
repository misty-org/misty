import { relativeTime } from "@misty/core/git/forgeWords";
import type { GitCommitItem } from "@misty/core/git/repositoryTypes";
import {
  ChangedFileRow,
  Icon,
  IconButton,
  Press,
  SearchField,
  SectionHeading,
  Spinner,
  Text,
  useLargeText,
  keyboardDismissMode,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import { Check, Copy, GitCommitHorizontal } from "lucide-react-native";
import { useMemo, useState } from "react";
import { FlatList, ScrollView, View } from "react-native";
import { askApp } from "@misty/agent-kit/host/appRequests";
import { useAsked, useDoing } from "@/state/asked";
import type { Pages } from "@/app/shell/pages";
import { AskedPage, useWorkspace } from "./AskedPage";

/** How many commits are read at a time. */
const atOnce = 50;

export function CommitsScreen({ route, navigation }: NativeStackScreenProps<Pages, "Commits">) {
  const { workspaceId } = route.params;
  const { computer, where } = useWorkspace(workspaceId);
  const asked = useAsked(computer?.id, "git.commits", { workspace: workspaceId, limit: atOnce });
  return (
    <AskedPage
      title="Commits"
      line={where}
      onBack={navigation.goBack}
      label="Reading the commits"
      computer={computer}
      asked={asked}
    >
      {({ commits }) => (
        <History
          // Older ones follow the newest one that was read, so a new commit starts the list again.
          key={commits[0]?.sha}
          first={commits}
          more={async (offset) => {
            if (!computer) return [];
            const older = await askApp(computer.id, "git.commits", {
              workspace: workspaceId,
              limit: atOnce,
              anchor: commits[0]?.sha,
              offset,
            });
            return older.commits;
          }}
          onOpen={(sha) => navigation.navigate("Commit", { workspaceId, sha })}
        />
      )}
    </AskedPage>
  );
}

function History({
  first,
  more,
  onOpen,
}: {
  first: GitCommitItem[];
  more: (offset: number) => Promise<GitCommitItem[]>;
  onOpen: (sha: string) => void;
}) {
  const [older, setOlder] = useState<GitCommitItem[]>([]);
  const [end, setEnd] = useState(first.length < atOnce);
  const [query, setQuery] = useState("");
  const { doing, problem, run } = useDoing();
  const all = useMemo(() => [...first, ...older], [first, older]);
  const wanted = query.trim().toLowerCase();
  const shown = wanted
    ? all.filter((item) =>
        [item.subject, item.body, item.author, item.sha].some((text) =>
          text?.toLowerCase().includes(wanted),
        ),
      )
    : all;
  const large = useLargeText();
  const read = () => {
    if (end || doing) return;
    void run("older", async () => {
      const next = await more(all.length);
      setOlder([...older, ...next]);
      setEnd(next.length < atOnce);
    });
  };
  return (
    <FlatList
      data={shown}
      keyExtractor={(item) => item.sha}
      contentContainerClassName="grow pb-10"
      keyboardDismissMode={keyboardDismissMode}
      keyboardShouldPersistTaps="handled"
      onEndReached={problem ? undefined : read}
      onEndReachedThreshold={0.6}
      ListHeaderComponent={
        <SearchField label="Search commits" value={query} onChangeText={setQuery} className="m-3" />
      }
      ListEmptyComponent={
        <Text tone="muted" className="p-6 text-center">
          {wanted ? "No commits match this search." : "No commits yet."}
        </Text>
      }
      ListFooterComponent={
        doing ? (
          <View className="items-center p-4">
            <Spinner label="Reading older commits" />
          </View>
        ) : problem ? (
          <Press
            className="items-center p-4"
            accessibilityLabel={`${problem} Try again`}
            onPress={read}
          >
            <Text
              size="meta"
              tone="danger"
              className="text-center"
            >{`${problem} Tap to try again.`}</Text>
          </Press>
        ) : undefined
      }
      renderItem={({ item }) => (
        <Press
          scrolls
          wash="bg-row-active"
          accessibilityLabel={`${item.subject}, ${item.author}, ${relativeTime(item.dateIso)}`}
          className="flex-row gap-3 px-4 py-2"
          onPress={() => onOpen(item.sha)}
        >
          <View className="pt-0.5">
            <Icon icon={GitCommitHorizontal} color="cream-muted" />
          </View>
          <View className="min-w-0 flex-1">
            <Text numberOfLines={large ? undefined : 2}>{item.subject}</Text>
            <Text size="meta" tone="muted">
              {item.author} · {relativeTime(item.dateIso)} ·{" "}
              <Text mono size="caption" tone="muted">
                {item.shortSha}
              </Text>
            </Text>
          </View>
        </Press>
      )}
    />
  );
}

export function CommitScreen({ route, navigation }: NativeStackScreenProps<Pages, "Commit">) {
  const { workspaceId, sha } = route.params;
  const { computer } = useWorkspace(workspaceId);
  const source = { kind: "commit", sha } as const;
  const asked = useAsked(computer?.id, "git.diff", { workspace: workspaceId, source });
  const about = useAsked(computer?.id, "git.commits", {
    workspace: workspaceId,
    limit: 1,
    anchor: sha,
  });
  const commit = about.answer?.commits[0];
  const [copied, setCopied] = useState(false);
  return (
    <AskedPage
      title={commit?.shortSha ?? sha.slice(0, 7)}
      line={commit ? `${commit.author} · ${relativeTime(commit.dateIso)}` : undefined}
      onBack={navigation.goBack}
      label="Reading the commit"
      computer={computer}
      asked={asked}
      actions={
        <IconButton
          label={copied ? "Copied" : "Copy the commit’s name"}
          icon={copied ? Check : Copy}
          onPress={() => {
            void Clipboard.setStringAsync(sha);
            setCopied(true);
            setTimeout(() => setCopied(false), 1500);
          }}
        />
      }
    >
      {({ files }) => (
        <ScrollView className="flex-1" contentContainerClassName="pb-10">
          {commit ? (
            <View className="gap-2 px-4 pt-4 pb-1">
              <Text selectable size="page" tone="bright" weight="semibold">
                {commit.subject}
              </Text>
              {commit.body?.trim() ? <Text selectable>{commit.body.trim()}</Text> : null}
            </View>
          ) : null}
          <SectionHeading title="Files" count={files.length} />
          {files.map((file) => (
            <ChangedFileRow
              key={file.path}
              {...file}
              onPress={() => navigation.navigate("Diff", { workspaceId, source, path: file.path })}
            />
          ))}
        </ScrollView>
      )}
    </AskedPage>
  );
}
