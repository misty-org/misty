import { extensionFacts, hubTabs, visibleExtensions, type HubTab } from "@misty/work/extensions/extension_items";
import type { ListedExtension } from "@misty/work/extensions/extension_requests";
import { askApp } from "@misty/work/host/app_requests";
import { Badge, ChoiceGroup, EmptyState, GroupRow, hasMark, Icon, IconButton, Mark, Notice, RowGroup, SearchField } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { FolderGit2, Folder, RefreshCw, ScrollText, Server } from "lucide-react-native";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { askAgain, useAsked, useDoing } from "@/model/asked";
import { AskedPage } from "@/repository/AskedPage";
import { useComputerPick } from "@/shell/ComputerPick";
import type { Pages } from "@/shell/pages";

const icons = { builtin: Folder, skill: ScrollText, mcp: Server };
const empty: Record<HubTab, string> = {
  installed: "No skills or MCP servers on this computer yet",
  available: "Everything available is installed",
  updates: "Everything is up to date",
  all: "No skills or MCP servers yet",
};

export function ExtensionMark({ item }: { item: ListedExtension }) {
  return hasMark(item.mark) ? <Mark of={item.mark} /> : <Icon icon={icons[item.kind]} color="cream-muted" />;
}

/** One computer's skills and MCP servers, and what could be added to it. */
export function ExtensionsScreen({ route, navigation }: NativeStackScreenProps<Pages, "Extensions">) {
  const { computer, line, choose, sheet } = useComputerPick(route.params?.computerId);
  const asked = useAsked(computer?.online ? computer.id : undefined, "extensions.list", {});
  const { doing, problem, run } = useDoing();
  const { bottom } = useSafeAreaInsets();
  const [tab, setTab] = useState<HubTab>("installed");
  const [query, setQuery] = useState("");
  const [current, setCurrent] = useState(false);
  const look = () =>
    void run("updates", async () => {
      if (!computer) return;
      setCurrent(false);
      const { items } = await askApp(computer.id, "extensions.list", { updates: true });
      await askAgain(computer.id, "extensions.list", {});
      if (items.some((item) => item.hasUpdate)) setTab("updates");
      else setCurrent(true);
    });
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
            <IconButton label="Extension repos" icon={FolderGit2} onPress={() => computer && navigation.navigate("ExtensionRepos", { computerId: computer.id })} />
            <IconButton label="Look for updates" icon={RefreshCw} disabled={Boolean(doing)} onPress={look} />
          </>
        }
      >
        {({ items }) => {
          const shown = visibleExtensions(items, tab, query);
          return (
            <>
              <View className="gap-2 px-3 pt-2 pb-1">
                <SearchField label="Search skills and MCP servers" value={query} onChangeText={setQuery} />
                <ChoiceGroup label="Which to show" value={tab} options={hubTabs} onChange={setTab} />
              </View>
              {doing ? <Notice message="Looking for updates…" className="mx-3 my-1" /> : current ? <Notice message="All extension repos are up to date." className="mx-3 my-1" /> : null}
              <ScrollView className="flex-1" keyboardShouldPersistTaps="handled" keyboardDismissMode="on-drag" contentContainerClassName="grow pt-1" contentContainerStyle={{ paddingBottom: bottom + 18 }}>
                {shown.length ? (
                  <RowGroup>
                    {shown.map((item) => (
                      <GroupRow
                        key={item.id}
                        face={<View className="w-5 items-center"><ExtensionMark item={item} /></View>}
                        label={item.name}
                        line={extensionFacts(item)}
                        lines={2}
                        end={item.hasUpdate ? <Badge tone="blue" label="Update" /> : item.securityVerdict === "blocked" ? <Badge tone="red" label="Blocked" /> : undefined}
                        spoken={item.hasUpdate ? "Update available" : item.securityVerdict === "blocked" ? "Blocked" : undefined}
                        onPress={item.builtin || !computer ? undefined : () => navigation.navigate("Extension", { computerId: computer.id, id: item.id })}
                      />
                    ))}
                  </RowGroup>
                ) : (
                  <EmptyState title={query.trim() ? "Nothing matches your search" : empty[tab]} />
                )}
              </ScrollView>
            </>
          );
        }}
      </AskedPage>
      {sheet()}
    </>
  );
}
