import { repoScriptsList } from "@misty/core/git/repoScripts";
import type { ProjectAccessClient } from "@misty/core/project/projectAccess";
import { diskPathOf, folderOn, parseRemoteFolder } from "@misty/core/project/remoteFolder";
import { ConfirmSheet, EmptyState, GroupRow, Notice, RowGroup, Text } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { FolderCog, Play } from "lucide-react-native";
import { useState } from "react";
import { ScrollView } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useDoing } from "@/state/asked";
import { askWorkspaces } from "@/state/workspaceStore";
import { AskedPage, useWorkspace } from "@/features/build/repository/AskedPage";
import type { Pages } from "@/app/shell/pages";
import { useProjectRead } from "./projectReads";
import { projectAt, useWorkspaceFolder } from "./projects";

const says: Record<string, string> = {
  setup: "Prepares a new worktree",
  dev: "Starts the project",
  settle: "Runs when work is done",
};

/** The setup of a worktree's repository. It is kept in the main folder, whatever this checkout's own file says. */
async function setupFor(folder: string, access: ProjectAccessClient) {
  const trees = await access.gitWorktreeList().catch(() => []);
  const own = diskPathOf(folder);
  const main = trees.find((tree) => tree.main);
  if (!main || main.path === own || !trees.some((tree) => tree.path === own)) return undefined;
  const at = parseRemoteFolder(folder);
  const server = at && parseRemoteFolder(at.path);
  const config = await projectAt(
    folderOn(at?.hostId, server ? folderOn(server.hostId, main.path) : main.path),
  ).repoScripts();
  const command = config?.scripts.setup?.trim();
  return command && config?.sha256 ? { command, sha256: config.sha256 } : undefined;
}

/** What a workspace's `misty.json` can run. A script runs in a terminal on the computer that has the workspace. */
export function ScriptsScreen({ route, navigation }: NativeStackScreenProps<Pages, "Scripts">) {
  const { workspaceId } = route.params;
  const { workspace, computer, where } = useWorkspace(workspaceId);
  const { folder, problem, reload } = useWorkspaceFolder(workspaceId);
  const project = folder ?? "";
  const scripts = useProjectRead(project, folder && "scripts", async (access) => ({
    config: await access.repoScripts(),
  }));
  const setup = useProjectRead(project, folder && "worktree setup", async (access) => ({
    found: await setupFor(project, access).catch(() => undefined),
  }));
  const { bottom } = useSafeAreaInsets();
  const { doing, problem: failed, run } = useDoing();
  const [picked, setPicked] = useState<{ name: string; command: string }>();
  const [asking, setAsking] = useState<"run" | "setup">();
  const [done, setDone] = useState(false);
  const file = scripts.answer?.config?.sourceFile || "misty.json";
  const again = setup.answer?.found;
  const name = computer?.name ?? "its computer";
  return (
    <>
      <AskedPage
        title="Scripts"
        line={where}
        onBack={navigation.goBack}
        label="Reading the scripts"
        computer={computer}
        asked={{
          answer: scripts.answer,
          problem: problem ?? scripts.problem,
          loading: !scripts.answer,
          reload: folder ? scripts.reload : reload,
        }}
        problem={failed}
      >
        {({ config }) => {
          const list = repoScriptsList(config);
          if (!list.length && !again)
            return (
              <EmptyState
                title="No scripts in this workspace"
                line="Add a misty.json with scripts to the project to run them from here."
              />
            );
          return (
            <ScrollView
              className="flex-1"
              contentContainerClassName="gap-4 pt-3"
              contentContainerStyle={{ paddingBottom: bottom + 18 }}
            >
              {done ? <Notice message="The worktree was set up again." className="mx-3" /> : null}
              {list.length ? (
                <RowGroup note={`From ${file}. They run in a terminal on ${name}.`}>
                  {list.map((script) => (
                    <GroupRow
                      key={script.name}
                      icon={Play}
                      label={script.name}
                      line={says[script.name] ?? script.command}
                      acts
                      disabled={!config?.sha256}
                      onPress={() => {
                        setPicked(script);
                        setAsking("run");
                      }}
                    />
                  ))}
                </RowGroup>
              ) : null}
              {again ? (
                <RowGroup note="Copies the files its repository names into this worktree and runs the setup, as when it was made.">
                  <GroupRow
                    icon={FolderCog}
                    label="Set up this worktree again"
                    acts
                    busy={doing === "setup"}
                    onPress={() => setAsking("setup")}
                  />
                </RowGroup>
              ) : null}
            </ScrollView>
          );
        }}
      </AskedPage>
      <ConfirmSheet
        open={asking === "run"}
        onClose={() => setAsking(undefined)}
        title={`Run ${picked?.name ?? ""}?`}
        body={`This is what ${file} runs in ${workspace?.name ?? "this workspace"} on ${name}. Running it allows this version of the file there, until it changes.`}
        confirm="Allow and run"
        onConfirm={async () => {
          const sha256 = scripts.answer?.config?.sha256;
          if (!picked || !sha256) return;
          // What is typed must be what was read, so a file that changed meanwhile is looked at again.
          const now = await projectAt(project).repoScripts();
          if (now?.sha256 !== sha256) {
            void scripts.reload();
            throw new Error(`${file} changed since you read it. Look at it again.`);
          }
          await projectAt(project).trustRepoScripts(file, sha256);
          navigation.navigate("Terminal", { workspaceId, run: picked.command });
        }}
      >
        <Command text={picked?.command} />
      </ConfirmSheet>
      <ConfirmSheet
        open={asking === "setup"}
        onClose={() => setAsking(undefined)}
        title="Set up this worktree again?"
        body={`This runs in it on ${name}. Files that are copied into it replace the ones that are there.`}
        confirm="Run setup"
        onConfirm={() => {
          setDone(false);
          // It can take minutes, so the page shows it and not the sheet.
          void run("setup", async () => {
            if (!computer || !again) return;
            await askWorkspaces(computer.id, "workspaces.setup", {
              workspace: workspaceId,
              sha256: again.sha256,
            });
            setDone(true);
          });
        }}
      >
        <Command text={again?.command} />
      </ConfirmSheet>
    </>
  );
}

const Command = ({ text }: { text?: string }) => (
  <Text mono selectable size="meta" className="rounded-lg bg-row-hover px-3 py-2.5">
    {text}
  </Text>
);
