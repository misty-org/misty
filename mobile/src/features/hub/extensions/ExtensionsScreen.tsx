import {
  extensionFacts,
  hubTabs,
  visibleExtensions,
  type HubTab,
} from "@misty/agent-kit/extensions/extensionItems";
import type { ListedExtension } from "@misty/agent-kit/extensions/extensionRequests";
import { askApp } from "@misty/agent-kit/host/appRequests";
import {
  Badge,
  ChoiceGroup,
  EmptyState,
  GroupRow,
  hasMark,
  Icon,
  IconButton,
  Mark,
  Notice,
  PageHeader,
  RowGroup,
  SearchField,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { FolderGit2, Folder, RefreshCw, ScrollText, Server } from "lucide-react-native";
import { useEffect, useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { askAgain, useAsked, useDoing } from "@/state/asked";
import { useExtensionCache } from "@/state/extensionCache";
import { AskedPage } from "@/features/build/repository/AskedPage";
import { useComputerPick } from "@/app/shell/ComputerPick";
import type { Pages } from "@/app/shell/pages";

const icons = { builtin: Folder, skill: ScrollText, mcp: Server };
const empty: Record<HubTab, string> = {
  installed: "No skills or MCP servers on this computer yet",
  available: "Everything available is installed",
  updates: "Everything is up to date",
  all: "No skills or MCP servers yet",
};

export function ExtensionMark({ item }: { item: ListedExtension }) {
  return hasMark(item.mark) ? (
    <Mark of={item.mark} />
  ) : (
    <Icon icon={icons[item.kind]} color="cream-muted" />
  );
}

/** One computer's skills and MCP servers, and what could be added to it. Shows the last saved list read-only when offline. */
export function ExtensionsScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "Extensions">) {
  const { computer, line, choose, sheet } = useComputerPick(route.params?.computerId);
  const online = Boolean(computer?.online);
  const asked = useAsked(online ? computer?.id : undefined, "extensions.list", {});
  const cached = useExtensionCache((state) =>
    computer ? state.byComputer[computer.id] : undefined,
  );
  const { doing, problem, run } = useDoing();
  const { bottom } = useSafeAreaInsets();
  const [tab, setTab] = useState<HubTab>("installed");
  const [query, setQuery] = useState("");
  const [current, setCurrent] = useState(false);

  useEffect(() => {
    if (computer?.id && online && asked.answer) {
      useExtensionCache.getState().save(computer.id, asked.answer);
    }
  }, [asked.answer, computer?.id, online]);

  const look = () =>
    void run("updates", async () => {
      if (!computer) return;
      setCurrent(false);
      const { items } = await askApp(computer.id, "extensions.list", { updates: true });
      const fresh = await askAgain(computer.id, "extensions.list", {});
      if (fresh) useExtensionCache.getState().save(computer.id, fresh);
      if (items.some((item) => item.hasUpdate)) setTab("updates");
      else setCurrent(true);
    });

  const renderList = (items: ListedExtension[], readOnly: boolean) => {
    const shown = visibleExtensions(items, tab, query);
    return (
      <>
        {readOnly && computer ? (
          <Notice
            message={`${computer.name} is offline. Showing its last saved skills and MCP servers (read-only).`}
            className="mx-3 mt-2"
          />
        ) : null}
        <View className="gap-2 px-3 pt-2 pb-1">
          <SearchField
            label="Search skills and MCP servers"
            value={query}
            onChangeText={setQuery}
          />
          <ChoiceGroup label="Which to show" value={tab} options={hubTabs} onChange={setTab} />
        </View>
        {!readOnly && doing ? (
          <Notice message="Looking for updates…" className="mx-3 my-1" />
        ) : !readOnly && current ? (
          <Notice message="All extension repos are up to date." className="mx-3 my-1" />
        ) : null}
        <ScrollView
          className="flex-1"
          keyboardShouldPersistTaps="handled"
          keyboardDismissMode="on-drag"
          contentContainerClassName="grow pt-1"
          contentContainerStyle={{ paddingBottom: bottom + 18 }}
        >
          {shown.length ? (
            <RowGroup>
              {shown.map((item) => (
                <GroupRow
                  key={item.id}
                  face={
                    <View className="w-5 items-center">
                      <ExtensionMark item={item} />
                    </View>
                  }
                  label={item.name}
                  line={extensionFacts(item)}
                  lines={2}
                  end={
                    item.hasUpdate ? (
                      <Badge tone="blue" label="Update" />
                    ) : item.securityVerdict === "blocked" ? (
                      <Badge tone="red" label="Blocked" />
                    ) : undefined
                  }
                  spoken={
                    item.hasUpdate
                      ? "Update available"
                      : item.securityVerdict === "blocked"
                        ? "Blocked"
                        : undefined
                  }
                  onPress={
                    item.builtin || !computer
                      ? undefined
                      : () =>
                          navigation.navigate("Extension", { computerId: computer.id, id: item.id })
                  }
                />
              ))}
            </RowGroup>
          ) : (
            <EmptyState title={query.trim() ? "Nothing matches your search" : empty[tab]} />
          )}
        </ScrollView>
      </>
    );
  };

  if (computer && !online && cached) {
    return (
      <>
        <View className="flex-1 bg-charcoal-bg">
          <PageHeader
            title="Skills and MCP servers"
            line={line}
            onPress={choose}
            onBack={navigation.goBack}
          />
          {renderList(cached.items, true)}
        </View>
        {sheet()}
      </>
    );
  }

  return (
    <>
      <AskedPage
        title="Skills and MCP servers"
        line={line}
        onPress={choose}
        onBack={navigation.goBack}
        label="Reading skills and MCP servers"
        computer={computer}
        nowhere="None of your computers has Misty yet"
        asked={asked}
        problem={problem}
        actions={
          <>
            <IconButton
              label="Extension repos"
              icon={FolderGit2}
              onPress={() =>
                computer && navigation.navigate("ExtensionRepos", { computerId: computer.id })
              }
            />
            <IconButton
              label="Look for updates"
              icon={RefreshCw}
              disabled={Boolean(doing)}
              onPress={look}
            />
          </>
        }
      >
        {({ items }) => renderList(items, false)}
      </AskedPage>
      {sheet()}
    </>
  );
}
