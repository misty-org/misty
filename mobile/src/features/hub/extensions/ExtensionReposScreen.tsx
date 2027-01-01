import { buildCompatibilityPrompt } from "@misty/agent-kit/extensions/compatibilityPrompt";
import { extensionCount, verdictBadges } from "@misty/agent-kit/extensions/extensionItems";
import type {
  ListedExtensionRepo,
  ScannedExtensionRepo,
} from "@misty/agent-kit/extensions/extensionRequests";
import { askApp } from "@misty/agent-kit/host/appRequests";
import {
  ActionSheet,
  Badge,
  Button,
  ButtonPair,
  ConfirmSheet,
  EmptyState,
  Field,
  FormBody,
  GroupRow,
  Notice,
  RowGroup,
  SectionHeading,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import { FolderGit2, RefreshCw, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { askAgain, useAsked, useDoing } from "@/state/asked";
import { useStore } from "@/state/store";
import { AskedPage } from "@/features/build/repository/AskedPage";
import type { Pages } from "@/app/shell/pages";

const facts = (repo: ListedExtensionRepo, formats?: string[]) =>
  [
    extensionCount(repo.extensions),
    formats && (formats.join(", ") || "no standard manifest found"),
    `commit ${repo.commit.slice(0, 7)}`,
  ]
    .filter(Boolean)
    .join(", ");

/** The GitHub repositories a computer takes skills and MCP servers from. Each is checked before it is added. */
export function ExtensionReposScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "ExtensionRepos">) {
  const { computerId } = route.params;
  const computer = useStore((state) => state.computers.find((item) => item.id === computerId));
  const asked = useAsked(computerId, "extensions.list", {});
  const { doing, problem, run } = useDoing();
  const [url, setUrl] = useState("");
  const [found, setFound] = useState<ScannedExtensionRepo>();
  const [copied, setCopied] = useState<string>();
  const [held, setHeld] = useState<ListedExtensionRepo>();
  const [sheet, setSheet] = useState<"menu" | "remove">();
  const read = () => askAgain(computerId, "extensions.list", {});
  const scan = (address: string) =>
    void run("scan", async () => {
      setFound(undefined);
      setFound(await askApp(computerId, "extensions.repo.scan", { url: address.trim() }));
    });
  const add = (repo: ScannedExtensionRepo) =>
    void run("add", async () => {
      await askApp(computerId, "extensions.repo.save", { url: repo.url, commit: repo.commit });
      setFound(undefined);
      setUrl("");
      await read();
    });
  return (
    <AskedPage
      title="Extension repos"
      line={computer?.name}
      onBack={navigation.goBack}
      label="Reading extension repos"
      computer={computer}
      nowhere="This computer isn’t yours anymore"
      asked={asked}
      problem={problem}
    >
      {({ repos }) => (
        <>
          <FormBody
            contentStyle={{ paddingTop: 14, paddingBottom: 18, gap: 18, flexGrow: 1 }}
            footClassName="px-3"
            foot={
              found && found.verdict !== "blocked" ? (
                <ButtonPair>
                  <Button
                    size="lg"
                    variant="quiet"
                    label="Cancel"
                    disabled={Boolean(doing)}
                    onPress={() => setFound(undefined)}
                  />
                  <Button
                    size="lg"
                    variant="primary"
                    label={found.verdict === "warning" ? "Add with warnings" : "Add repo"}
                    busy={doing === "add"}
                    onPress={() => add(found)}
                  />
                </ButtonPair>
              ) : (
                <Button
                  size="lg"
                  variant="primary"
                  label="Scan repo"
                  busy={doing === "scan"}
                  disabled={!url.trim()}
                  onPress={() => scan(url)}
                />
              )
            }
          >
            <View className="px-3">
              <Field
                label="GitHub repository"
                hint="Misty reads a public repository and checks it before anything is added."
                placeholder="github.com/owner/repo"
                value={url}
                onChangeText={(text) => {
                  setUrl(text);
                  setFound(undefined);
                }}
                autoCapitalize="none"
                autoCorrect={false}
                keyboardType="url"
                returnKeyType="search"
                onSubmitEditing={() => url.trim() && scan(url)}
              />
            </View>
            {found ? (
              <View>
                <SectionHeading title="Scan result" />
                <RowGroup>
                  <GroupRow
                    icon={FolderGit2}
                    label={found.name}
                    line={facts(found, found.formats)}
                    end={
                      <Badge
                        tone={verdictBadges[found.verdict].tone}
                        label={verdictBadges[found.verdict].label}
                      />
                    }
                  />
                  {found.findings.map((finding, index) => (
                    <GroupRow
                      key={index}
                      label={finding.message}
                      line={finding.path}
                      end={
                        <Badge
                          tone={finding.critical ? "red" : "amber"}
                          label={finding.critical ? "Blocked" : "Warning"}
                        />
                      }
                    />
                  ))}
                </RowGroup>
                {found.extensions ? null : (
                  <Notice
                    message={
                      copied === found.url
                        ? "The prompt was copied. Give it to an agent, and it writes the manifest this repository needs."
                        : "No Misty, Claude, MCP, or SKILL.md manifest was found in it."
                    }
                    action={{
                      label: copied === found.url ? "Copied" : "Copy AI prompt",
                      onPress: () =>
                        void Clipboard.setStringAsync(buildCompatibilityPrompt(found.url)).then(
                          () => setCopied(found.url),
                        ),
                    }}
                    className="mx-3 mt-2"
                  />
                )}
              </View>
            ) : null}
            {repos.length ? (
              <View>
                <SectionHeading title="Added" count={repos.length} />
                <RowGroup>
                  {repos.map((repo) => (
                    <GroupRow
                      key={repo.url}
                      icon={FolderGit2}
                      label={repo.name}
                      line={facts(repo)}
                      acts
                      busy={doing === repo.url}
                      onPress={() => {
                        setHeld(repo);
                        setSheet("menu");
                      }}
                    />
                  ))}
                </RowGroup>
              </View>
            ) : found ? null : (
              <EmptyState title="No extension repos added yet" />
            )}
          </FormBody>
          <ActionSheet
            open={sheet === "menu"}
            onClose={() => setSheet(undefined)}
            label={held?.name ?? ""}
            rows={
              held
                ? [
                    {
                      label: "Scan again",
                      icon: RefreshCw,
                      onPress: () => {
                        setUrl(held.url);
                        scan(held.url);
                      },
                    },
                    {
                      label: "Remove",
                      icon: Trash2,
                      danger: true,
                      onPress: () => setSheet("remove"),
                    },
                  ]
                : []
            }
          />
          <ConfirmSheet
            open={sheet === "remove"}
            onClose={() => setSheet(undefined)}
            title={`Remove ${held?.name ?? ""}?`}
            body="Its skills and MCP servers are no longer listed or used on that computer."
            confirm="Remove"
            danger
            onConfirm={async () => {
              if (held) await askApp(computerId, "extensions.repo.remove", { url: held.url });
              await read();
            }}
          />
        </>
      )}
    </AskedPage>
  );
}
