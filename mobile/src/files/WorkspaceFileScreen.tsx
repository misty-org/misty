import { folderOf, nameOf } from "@misty/work/files/workspace_files";
import { documentPath, isUnsaved } from "@misty/work/project/open_documents";
import { EmptyState, IconButton, PageHeader, PaneLoading } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { SquareCode } from "lucide-react-native";
import { useEffect } from "react";
import { View } from "react-native";
import { aboutCode, askAgent, AskAgentSheet } from "@/editor/ask_agent";
import { documents } from "@/editor/documents";
import { useWorkspaceFolder } from "@/editor/projects";
import { workspaceGone } from "@/model/asked";
import { useWorkspace } from "@/repository/AskedPage";
import type { Pages } from "@/shell/pages";
import { FileActions } from "./FileActions";
import { FilePane, type FileControls } from "./FilePane";

/**
 * A file in a workspace, read from its computer. Its text can be changed and saved back there. What isn't saved stays
 * on the phone when the page is left, and the Editor shows the same.
 */
export function WorkspaceFileScreen({ route, navigation }: NativeStackScreenProps<Pages, "WorkspaceFile">) {
  const { workspaceId, path, line } = route.params;
  const { workspace, computer, where } = useWorkspace(workspaceId);
  const { folder, problem, reload } = useWorkspaceFolder(workspaceId);
  const header = (controls?: FileControls) => (
    <>
      <PageHeader
        title={`${controls?.dirty ? "• " : ""}${nameOf(path)}`}
        line={folderOf(path) || where}
        onBack={navigation.goBack}
        actions={
          controls ? (
            <>
              {controls.editing ? null : <IconButton label="Open in Editor" icon={SquareCode} onPress={() => navigation.navigate("Editor", { workspaceId, path, line })} />}
              <FileActions relative={path} controls={controls} />
            </>
          ) : undefined
        }
      />
      {/* Dragging a selection sideways must not also swipe the page away. The screen's edge still does. */}
      <SwipeBack on={!controls || (!controls.editing && !controls.source)} set={(on) => navigation.setOptions({ fullScreenGestureEnabled: on })} />
    </>
  );
  if (!workspace || !folder)
    return (
      <View className="flex-1 bg-charcoal-bg">
        {header()}
        {workspace ? <PaneLoading label="Finding the workspace" problem={problem} onRetry={reload} /> : <EmptyState title={workspaceGone} />}
      </View>
    );
  return (
    <>
      <FilePane
        key={`${folder} ${path}`}
        project={folder}
        relative={path}
        line={line}
        computer={computer?.name ?? "The computer"}
        header={header}
        onOpen={(place) => navigation.push("WorkspaceFile", { workspaceId, path: place.relative, line: place.line })}
        onAsk={(selection, instruction) => {
          const document = documents.get(documentPath(folder, path));
          askAgent(workspaceId, aboutCode(path, selection, document ? isUnsaved(document) : false, instruction));
        }}
      />
      <AskAgentSheet />
    </>
  );
}

function SwipeBack({ on, set }: { on: boolean; set: (on: boolean) => void }) {
  useEffect(() => {
    set(on);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [on]);
  return null;
}
