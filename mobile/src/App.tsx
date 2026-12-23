import { useThemeColor } from "@misty/ui-native";
import { DarkTheme, DefaultTheme, NavigationContainer, createNavigationContainerRef } from "@react-navigation/native";
import { createNativeStackNavigator } from "@react-navigation/native-stack";
import { StatusBar } from "expo-status-bar";
import { useState } from "react";
import { useColorScheme } from "react-native";
import { GestureHandlerRootView } from "react-native-gesture-handler";
import { KeyboardProvider } from "react-native-keyboard-controller";
import { SafeAreaProvider, initialWindowMetrics } from "react-native-safe-area-context";
import { BotEditorScreen } from "./bots/BotEditorScreen";
import { BotScreen } from "./bots/BotScreen";
import { DeviceWorkScreen } from "./bots/DeviceWorkScreen";
import { CallHost } from "./calls/CallHost";
import { CallScreen } from "./calls/CallScreen";
import { ChatMembersScreen } from "./chats/ChatMembersScreen";
import { ChatMessagesScreen } from "./chats/ChatMessagesScreen";
import { ChatScreen } from "./chats/ChatScreen";
import { ThreadScreen } from "./chats/ThreadScreen";
import { FileScreen } from "./library/FileScreen";
import { PickFolderScreen } from "./places/PickFolderScreen";
import { PlacedFileScreen } from "./places/PlacedFileScreen";
import { PlaceScreen } from "./places/PlaceScreen";
import { DevicesScreen } from "./settings/DevicesScreen";
import { LabelsScreen } from "./projects/LabelsScreen";
import { NewProjectScreen } from "./projects/NewProjectScreen";
import { ProjectScreen } from "./projects/ProjectScreen";
import { ProjectFieldScreen } from "./projects/ProjectFieldScreen";
import { ProjectPeopleScreen } from "./projects/ProjectPeopleScreen";
import { ProjectTemplateScreen } from "./projects/ProjectTemplateScreen";
import { ProjectWorkflowScreen } from "./projects/ProjectWorkflowScreen";
import { ProjectsScreen } from "./projects/ProjectsScreen";
import { ChangesScreen } from "./repository/ChangesScreen";
import { CheckScreen } from "./repository/CheckScreen";
import { CommitScreen, CommitsScreen } from "./repository/CommitsScreen";
import { ConflictScreen } from "./repository/ConflictScreen";
import { DiffScreen } from "./repository/DiffScreen";
import { IssueScreen } from "./repository/IssueScreen";
import { IssuesScreen } from "./repository/IssuesScreen";
import { NewIssueScreen } from "./repository/NewIssueScreen";
import { PullRequestScreen } from "./repository/PullRequestScreen";
import { PullRequestsScreen } from "./repository/PullRequestsScreen";
import { PhoneNotices } from "./notices/PhoneNotices";
import { NotificationsScreen } from "./settings/NotificationsScreen";
import { SettingsScreen } from "./settings/SettingsScreen";
import type { Pages } from "./shell/pages";
import { Home } from "./shell/Home";
import { useTypingEnds } from "./shell/typing_ends";
import { TaskScreen } from "./tasks/TaskScreen";
import { TerminalScreen } from "./terminal/TerminalScreen";
import { FolderScreen } from "./files/FolderScreen";
import { WorkspaceFileScreen } from "./files/WorkspaceFileScreen";
import { ConversationScreen } from "./work/ConversationScreen";
import { OverviewScreen } from "./work/OverviewScreen";
import { ExtensionReposScreen } from "./extensions/ExtensionReposScreen";
import { ExtensionScreen } from "./extensions/ExtensionScreen";
import { ExtensionsScreen } from "./extensions/ExtensionsScreen";
import { AttachmentScreen } from "./chats/AttachmentScreen";
import { ChannelAccessScreen } from "./spaces/ChannelAccessScreen";
import { ChannelEditorScreen } from "./spaces/ChannelEditorScreen";
import { SpacePeopleScreen } from "./spaces/SpacePeopleScreen";
import { SpaceRoleScreen } from "./spaces/SpaceRoleScreen";
import { SpaceRolesScreen } from "./spaces/SpaceRolesScreen";
import { SpaceScreen } from "./spaces/SpaceScreen";
import { MemoryEditorScreen } from "./memory/MemoryEditorScreen";
import { MemoryScreen } from "./memory/MemoryScreen";
import { UsageScreen } from "./usage/UsageScreen";
import { AddWorkspaceScreen } from "./workspaces/AddWorkspaceScreen";
import { NewWorktreeScreen } from "./workspaces/NewWorktreeScreen";
import { WorkspaceScreen } from "./workspaces/WorkspaceScreen";
import { WorkspacesScreen } from "./workspaces/WorkspacesScreen";

const Stack = createNativeStackNavigator<Pages>();
const pages = createNavigationContainerRef<Pages>();

export function App() {
  const background = useThemeColor("charcoal-bg");
  useTypingEnds();
  const base = useColorScheme() === "light" ? DefaultTheme : DarkTheme;
  const [page, setPage] = useState<keyof Pages>("Home");
  const [ready, setReady] = useState(false);
  return (
    <GestureHandlerRootView style={{ flex: 1 }}>
      <SafeAreaProvider initialMetrics={initialWindowMetrics}>
        <KeyboardProvider>
          <CallHost onCallPage={page === "Call"} onOpen={() => pages.isReady() && pages.navigate("Call")}>
            <NavigationContainer
              ref={pages}
              theme={{ ...base, colors: { ...base.colors, background } }}
              onReady={() => setReady(true)}
              onStateChange={() => setPage(pages.getCurrentRoute()?.name ?? "Home")}
            >
              <StatusBar style="auto" />
              {/* The notification Misty was opened with can only lead to a page once there are pages. */}
              {ready && <PhoneNotices />}
              <Stack.Navigator screenOptions={{ headerShown: false, fullScreenGestureEnabled: true }}>
                <Stack.Screen name="Home" component={Home} />
                <Stack.Screen name="Conversation" component={ConversationScreen} />
                <Stack.Screen name="Bot" component={BotScreen} />
                <Stack.Screen name="BotEditor" component={BotEditorScreen} />
                <Stack.Screen name="DeviceWork" component={DeviceWorkScreen} />
                <Stack.Screen name="Overview" component={OverviewScreen} />
                <Stack.Screen name="Workspaces" component={WorkspacesScreen} />
                <Stack.Screen name="Workspace" component={WorkspaceScreen} />
                <Stack.Screen name="AddWorkspace" component={AddWorkspaceScreen} />
                <Stack.Screen name="NewWorktree" component={NewWorktreeScreen} />
                <Stack.Screen name="Folder" component={FolderScreen} />
                <Stack.Screen name="WorkspaceFile" component={WorkspaceFileScreen} />
                <Stack.Screen name="Terminal" component={TerminalScreen} />
                <Stack.Screen name="Changes" component={ChangesScreen} />
                <Stack.Screen name="Diff" component={DiffScreen} />
                <Stack.Screen name="Conflict" component={ConflictScreen} />
                <Stack.Screen name="Commits" component={CommitsScreen} />
                <Stack.Screen name="Commit" component={CommitScreen} />
                <Stack.Screen name="PullRequests" component={PullRequestsScreen} />
                <Stack.Screen name="PullRequest" component={PullRequestScreen} />
                <Stack.Screen name="Check" component={CheckScreen} />
                <Stack.Screen name="Issues" component={IssuesScreen} />
                <Stack.Screen name="Issue" component={IssueScreen} />
                <Stack.Screen name="NewIssue" component={NewIssueScreen} />
                <Stack.Screen name="Chat" component={ChatScreen} />
                <Stack.Screen name="Call" component={CallScreen} />
                <Stack.Screen name="Thread" component={ThreadScreen} />
                <Stack.Screen name="ChatMembers" component={ChatMembersScreen} />
                <Stack.Screen name="ChatMessages" component={ChatMessagesScreen} />
                <Stack.Screen name="Task" component={TaskScreen} />
                <Stack.Screen name="Projects" component={ProjectsScreen} />
                <Stack.Screen name="NewProject" component={NewProjectScreen} />
                <Stack.Screen name="Project" component={ProjectScreen} />
                <Stack.Screen name="ProjectPeople" component={ProjectPeopleScreen} />
                <Stack.Screen name="ProjectWorkflow" component={ProjectWorkflowScreen} />
                <Stack.Screen name="ProjectField" component={ProjectFieldScreen} />
                <Stack.Screen name="ProjectTemplate" component={ProjectTemplateScreen} />
                <Stack.Screen name="Labels" component={LabelsScreen} />
                <Stack.Screen name="File" component={FileScreen} />
                <Stack.Screen name="Place" component={PlaceScreen} />
                <Stack.Screen name="PlacedFile" component={PlacedFileScreen} />
                <Stack.Screen name="PickFolder" component={PickFolderScreen} options={{ animation: "slide_from_bottom" }} />
                <Stack.Screen name="Settings" component={SettingsScreen} />
                <Stack.Screen name="Attachment" component={AttachmentScreen} />
                <Stack.Screen name="Space" component={SpaceScreen} />
                <Stack.Screen name="SpacePeople" component={SpacePeopleScreen} />
                <Stack.Screen name="SpaceRoles" component={SpaceRolesScreen} />
                <Stack.Screen name="SpaceRole" component={SpaceRoleScreen} />
                <Stack.Screen name="ChannelEditor" component={ChannelEditorScreen} />
                <Stack.Screen name="ChannelAccess" component={ChannelAccessScreen} />
                <Stack.Screen name="Memory" component={MemoryScreen} />
                <Stack.Screen name="MemoryEditor" component={MemoryEditorScreen} />
                <Stack.Screen name="Extensions" component={ExtensionsScreen} />
                <Stack.Screen name="Extension" component={ExtensionScreen} />
                <Stack.Screen name="ExtensionRepos" component={ExtensionReposScreen} />
                <Stack.Screen name="Usage" component={UsageScreen} />
                <Stack.Screen name="Notifications" component={NotificationsScreen} />
                <Stack.Screen name="Devices" component={DevicesScreen} />
              </Stack.Navigator>
            </NavigationContainer>
          </CallHost>
        </KeyboardProvider>
      </SafeAreaProvider>
    </GestureHandlerRootView>
  );
}
