import { useThemeColor } from "@misty/ui-native";
import { DarkTheme, DefaultTheme, NavigationContainer } from "@react-navigation/native";
import { createNativeStackNavigator } from "@react-navigation/native-stack";
import { StatusBar } from "expo-status-bar";
import { useColorScheme } from "react-native";
import { GestureHandlerRootView } from "react-native-gesture-handler";
import { KeyboardProvider } from "react-native-keyboard-controller";
import { SafeAreaProvider, initialWindowMetrics } from "react-native-safe-area-context";
import { BotEditorScreen } from "./bots/BotEditorScreen";
import { BotScreen } from "./bots/BotScreen";
import { HandedOffScreen } from "./bots/HandedOffScreen";
import { ChatMembersScreen } from "./chats/ChatMembersScreen";
import { ChatMessagesScreen } from "./chats/ChatMessagesScreen";
import { ChatScreen } from "./chats/ChatScreen";
import { ThreadScreen } from "./chats/ThreadScreen";
import { FileScreen } from "./library/FileScreen";
import { PickFolderScreen } from "./places/PickFolderScreen";
import { PlacedFileScreen } from "./places/PlacedFileScreen";
import { PlaceScreen } from "./places/PlaceScreen";
import { DevicesScreen } from "./settings/DevicesScreen";
import { ChangesScreen } from "./repository/ChangesScreen";
import { CommitScreen, CommitsScreen } from "./repository/CommitsScreen";
import { ConflictScreen } from "./repository/ConflictScreen";
import { DiffScreen } from "./repository/DiffScreen";
import { PullRequestScreen } from "./repository/PullRequestScreen";
import { PullRequestsScreen } from "./repository/PullRequestsScreen";
import { SettingsScreen } from "./settings/SettingsScreen";
import type { Pages } from "./shell/pages";
import { Home } from "./shell/Home";
import { TaskScreen } from "./tasks/TaskScreen";
import { TerminalScreen } from "./terminal/TerminalScreen";
import { FolderScreen } from "./files/FolderScreen";
import { WorkspaceFileScreen } from "./files/WorkspaceFileScreen";
import { ConversationScreen } from "./work/ConversationScreen";
import { OverviewScreen } from "./work/OverviewScreen";
import { ExtensionReposScreen } from "./extensions/ExtensionReposScreen";
import { ExtensionScreen } from "./extensions/ExtensionScreen";
import { ExtensionsScreen } from "./extensions/ExtensionsScreen";
import { MemoryEditorScreen } from "./memory/MemoryEditorScreen";
import { MemoryScreen } from "./memory/MemoryScreen";
import { UsageScreen } from "./usage/UsageScreen";
import { AddWorkspaceScreen } from "./workspaces/AddWorkspaceScreen";
import { NewWorktreeScreen } from "./workspaces/NewWorktreeScreen";
import { WorkspaceScreen } from "./workspaces/WorkspaceScreen";
import { WorkspacesScreen } from "./workspaces/WorkspacesScreen";

const Stack = createNativeStackNavigator<Pages>();

export function App() {
  const background = useThemeColor("charcoal-bg");
  const base = useColorScheme() === "light" ? DefaultTheme : DarkTheme;
  return (
    <GestureHandlerRootView style={{ flex: 1 }}>
      <SafeAreaProvider initialMetrics={initialWindowMetrics}>
        <KeyboardProvider>
          <NavigationContainer theme={{ ...base, colors: { ...base.colors, background } }}>
            <StatusBar style="auto" />
            <Stack.Navigator screenOptions={{ headerShown: false, fullScreenGestureEnabled: true }}>
              <Stack.Screen name="Home" component={Home} />
              <Stack.Screen name="Conversation" component={ConversationScreen} />
              <Stack.Screen name="Bot" component={BotScreen} />
              <Stack.Screen name="BotEditor" component={BotEditorScreen} />
              <Stack.Screen name="HandedOff" component={HandedOffScreen} />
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
              <Stack.Screen name="Chat" component={ChatScreen} />
              <Stack.Screen name="Thread" component={ThreadScreen} />
              <Stack.Screen name="ChatMembers" component={ChatMembersScreen} />
              <Stack.Screen name="ChatMessages" component={ChatMessagesScreen} />
              <Stack.Screen name="Task" component={TaskScreen} />
              <Stack.Screen name="File" component={FileScreen} />
              <Stack.Screen name="Place" component={PlaceScreen} />
              <Stack.Screen name="PlacedFile" component={PlacedFileScreen} />
              <Stack.Screen name="PickFolder" component={PickFolderScreen} options={{ animation: "slide_from_bottom" }} />
              <Stack.Screen name="Settings" component={SettingsScreen} />
              <Stack.Screen name="Memory" component={MemoryScreen} />
              <Stack.Screen name="MemoryEditor" component={MemoryEditorScreen} />
              <Stack.Screen name="Extensions" component={ExtensionsScreen} />
              <Stack.Screen name="Extension" component={ExtensionScreen} />
              <Stack.Screen name="ExtensionRepos" component={ExtensionReposScreen} />
              <Stack.Screen name="Usage" component={UsageScreen} />
              <Stack.Screen name="Devices" component={DevicesScreen} />
            </Stack.Navigator>
          </NavigationContainer>
        </KeyboardProvider>
      </SafeAreaProvider>
    </GestureHandlerRootView>
  );
}
