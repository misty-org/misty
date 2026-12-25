import { Button, DiffColors, MistyMark, Notice, Text, useThemeColor } from "@misty/ui-native";
import { DarkTheme, DefaultTheme, NavigationContainer, createNavigationContainerRef, StackActions } from "@react-navigation/native";
import { createNativeStackNavigator } from "@react-navigation/native-stack";
import { StatusBar } from "expo-status-bar";
import { Lock } from "lucide-react-native";
import { useEffect, useState } from "react";
import { AppState, View, useColorScheme } from "react-native";
import { GestureHandlerRootView } from "react-native-gesture-handler";
import { KeyboardProvider } from "react-native-keyboard-controller";
import { SafeAreaProvider, initialWindowMetrics } from "react-native-safe-area-context";
import { AutomationScreen } from "./bots/AutomationScreen";
import { BotEditorScreen } from "./bots/BotEditorScreen";
import { BotScreen } from "./bots/BotScreen";
import { GroupScreen } from "./bots/GroupScreen";
import { GroupsScreen } from "./bots/GroupsScreen";
import { JobFileScreen } from "./bots/JobFileScreen";
import { JobScreen } from "./bots/JobScreen";
import { PartScreen } from "./bots/PartScreen";
import { CalendarScreen } from "./calendar/CalendarScreen";
import { CallHost } from "./calls/CallHost";
import { CallScreen } from "./calls/CallScreen";
import { AttachmentScreen } from "./chats/AttachmentScreen";
import { ChatMembersScreen } from "./chats/ChatMembersScreen";
import { ChatMessagesScreen } from "./chats/ChatMessagesScreen";
import { ChatScreen } from "./chats/ChatScreen";
import { ThreadScreen } from "./chats/ThreadScreen";
import { ExtensionReposScreen } from "./extensions/ExtensionReposScreen";
import { ExtensionScreen } from "./extensions/ExtensionScreen";
import { ExtensionsScreen } from "./extensions/ExtensionsScreen";
import { FolderScreen } from "./files/FolderScreen";
import { WorkspaceFileScreen } from "./files/WorkspaceFileScreen";
import { FileDetailsScreen } from "./library/FileDetailsScreen";
import { FileScreen } from "./library/FileScreen";
import { MemoryEditorScreen } from "./memory/MemoryEditorScreen";
import { MemoryScreen } from "./memory/MemoryScreen";
import { useAccount } from "./model/account_store";
import { useDiffLook } from "./model/diff_look";
import "./model/forget_account";
import { usePresenceLock } from "./model/presence_lock";
import { startUpdates } from "./model/updates";
import { AccountNotices } from "./notices/AccountNotices";
import { PhoneNotices } from "./notices/PhoneNotices";
import { OpenedCodeLink, OpenedLinks } from "./shell/OpenedLinks";
import { CheckEmailScreen } from "./onboarding/CheckEmailScreen";
import { ConfirmPhoneScreen } from "./onboarding/ConfirmPhoneScreen";
import { ComputerSignInScreen } from "./onboarding/ComputerSignInScreen";
import { CreateAccountScreen } from "./onboarding/CreateAccountScreen";
import { ForgotPasswordScreen } from "./onboarding/ForgotPasswordScreen";
import { SecondFactorScreen } from "./onboarding/SecondFactorScreen";
import { ServerScreen } from "./onboarding/ServerScreen";
import { SetupScreen } from "./onboarding/SetupScreen";
import { SignInScreen } from "./onboarding/SignInScreen";
import { StoppedScreen } from "./onboarding/StoppedScreen";
import { WelcomeScreen } from "./onboarding/WelcomeScreen";
import { AlbumsScreen } from "./places/AlbumsScreen";
import { ArchiveScreen } from "./places/ArchiveScreen";
import { ArrangeScreen } from "./places/ArrangeScreen";
import { CompareScreen } from "./places/CompareScreen";
import { DatesScreen } from "./places/DatesScreen";
import { DuplicatesScreen } from "./places/DuplicatesScreen";
import { FilesOverviewScreen } from "./places/FilesOverviewScreen";
import { KeptScreen } from "./places/KeptScreen";
import { MapScreen } from "./places/MapScreen";
import { PickFolderScreen } from "./places/PickFolderScreen";
import { PlacedFileScreen } from "./places/PlacedFileScreen";
import { PlaceScreen } from "./places/PlaceScreen";
import { RenameScreen } from "./places/RenameScreen";
import { SizesScreen } from "./places/SizesScreen";
import { TransfersScreen } from "./places/TransfersScreen";
import { TrashScreen } from "./places/TrashScreen";
import { VersionsScreen } from "./places/VersionsScreen";
import { LabelsScreen } from "./projects/LabelsScreen";
import { NewProjectScreen } from "./projects/NewProjectScreen";
import { ProjectFieldScreen } from "./projects/ProjectFieldScreen";
import { ProjectPeopleScreen } from "./projects/ProjectPeopleScreen";
import { ProjectScreen } from "./projects/ProjectScreen";
import { ProjectTemplateScreen } from "./projects/ProjectTemplateScreen";
import { ProjectWorkflowScreen } from "./projects/ProjectWorkflowScreen";
import { ProjectsScreen } from "./projects/ProjectsScreen";
import { ChangesScreen } from "./repository/ChangesScreen";
import { CheckScreen } from "./repository/CheckScreen";
import { CommitScreen, CommitsScreen } from "./repository/CommitsScreen";
import { EditorScreen } from "./editor/EditorScreen";
import { BranchesScreen } from "./git/BranchesScreen";
import { BlameScreen, FileHistoryScreen, ProjectConflictScreen, ProjectDiffScreen } from "./git/FileScreens";
import { HistoryScreen, ProjectCommitScreen } from "./git/HistoryScreen";
import { RemotesScreen, StashesScreen, TagsScreen } from "./git/ListScreens";
import { RebaseScreen } from "./git/RebaseScreen";
import { BisectScreen, SubmodulesScreen, UndoScreen, WorktreesScreen } from "./git/RepositoryScreens";
import { ConflictScreen } from "./repository/ConflictScreen";
import { DiffScreen } from "./repository/DiffScreen";
import { GuidedReviewScreen } from "./repository/GuidedReviewScreen";
import { InboxScreen } from "./repository/InboxScreen";
import { IssueScreen } from "./repository/IssueScreen";
import { IssuesScreen } from "./repository/IssuesScreen";
import { NewIssueScreen } from "./repository/NewIssueScreen";
import { PullRequestScreen } from "./repository/PullRequestScreen";
import { PullRequestsScreen } from "./repository/PullRequestsScreen";
import { TrackerIssueScreen } from "./repository/TrackerIssueScreen";
import { TrackersScreen } from "./repository/TrackersScreen";
import { AccountsScreen } from "./settings/AccountsScreen";
import { AboutScreen } from "./settings/AboutScreen";
import { AppearanceScreen } from "./settings/AppearanceScreen";
import { ConfirmDeviceScreen } from "./settings/ConfirmDeviceScreen";
import { ApproveSignInScreen } from "./settings/ApproveSignInScreen";
import { BlockedScreen } from "./settings/BlockedScreen";
import { ComputerLogScreen } from "./settings/ComputerLogScreen";
import { ComputerPermissionsScreen } from "./settings/ComputerPermissionsScreen";
import { ComputerScreen } from "./settings/ComputerScreen";
import { ComputersScreen } from "./settings/ComputersScreen";
import { ConnectComputerScreen } from "./settings/ConnectComputerScreen";
import { DeleteAccountScreen } from "./settings/DeleteAccountScreen";
import { DiffsScreen } from "./settings/DiffsScreen";
import { DeviceTrustScreen } from "./settings/DeviceTrustScreen";
import { LicensesScreen } from "./settings/LicensesScreen";
import { NotificationsScreen } from "./settings/NotificationsScreen";
import { PasswordScreen } from "./settings/PasswordScreen";
import { ProfileScreen } from "./settings/ProfileScreen";
import { RecoveryScreen } from "./settings/RecoveryScreen";
import { SecurityScreen } from "./settings/SecurityScreen";
import { SessionsScreen } from "./settings/SessionsScreen";
import { SettingsScreen } from "./settings/SettingsScreen";
import { StatusScreen } from "./settings/StatusScreen";
import { StorageScreen } from "./settings/StorageScreen";
import { TwoFactorScreen } from "./settings/TwoFactorScreen";
import { WhatsNewScreen } from "./settings/WhatsNewScreen";
import { besideOptions, PageBeside, PagesBeside } from "./shell/Beside";
import { Home } from "./shell/Home";
import { openTab } from "./shell/home_tab";
import { useBeside } from "./shell/opened";
import type { Pages } from "./shell/pages";
import { useTypingEnds } from "./shell/typing_ends";
import { ChannelAccessScreen } from "./spaces/ChannelAccessScreen";
import { ChannelEditorScreen } from "./spaces/ChannelEditorScreen";
import { SpacePeopleScreen } from "./spaces/SpacePeopleScreen";
import { SpaceRoleScreen } from "./spaces/SpaceRoleScreen";
import { SpaceRolesScreen } from "./spaces/SpaceRolesScreen";
import { SpaceScreen } from "./spaces/SpaceScreen";
import { EditorAiScreen } from "./settings/EditorAiScreen";
import { StorageAccountScreen } from "./settings/StorageAccountScreen";
import { StorageAccountsScreen } from "./settings/StorageAccountsScreen";
import { TaskScreen } from "./tasks/TaskScreen";
import { TerminalScreen } from "./terminal/TerminalScreen";
import { UsageScreen } from "./usage/UsageScreen";
import { ArchivedScreen } from "./work/ArchivedScreen";
import { ConversationScreen } from "./work/ConversationScreen";
import { OverviewScreen } from "./work/OverviewScreen";
import { TasksScreen as BackgroundTasksScreen } from "./work/TasksScreen";
import { AddWorkspaceScreen } from "./workspaces/AddWorkspaceScreen";
import { NewWorktreeScreen } from "./workspaces/NewWorktreeScreen";
import { CleanupScreen } from "./workspaces/CleanupScreen";
import { ScriptsScreen } from "./workspaces/ScriptsScreen";
import { WorkspaceScreen } from "./workspaces/WorkspaceScreen";
import { WorkspacesScreen } from "./workspaces/WorkspacesScreen";

const Stack = createNativeStackNavigator<Pages>();
const pages = createNavigationContainerRef<Pages>();

function StandaloneCalendarScreen() {
  return <CalendarScreen standalone />;
}

/** Which pages exist depends on the account: getting in, setting up, or the app itself. */
export function App() {
  const background = useThemeColor("charcoal-bg");
  useTypingEnds();
  const [page, setPage] = useState<keyof Pages>("Home");
  const [ready, setReady] = useState(false);
  const beside = useBeside();
  const light = useColorScheme() === "light";
  const base = light ? DefaultTheme : DarkTheme;
  const { account, stop, check } = useAccount();
  const settingUp = useAccount((state) => state.setup.length > 0);
  const { locked, unlocking, error: lockError, onAppStateChange, unlock } = usePresenceLock();

  const ended = stop === "expired";
  const covered = Boolean(stop) && !ended;
  const inside = Boolean(account) && !stop && !settingUp;

  useEffect(() => {
    const look = () => void check().catch(() => undefined);
    look();
    const watching = AppState.addEventListener("change", (nextState) => {
      onAppStateChange(nextState, Boolean(useAccount.getState().account));
      if (nextState === "active") look();
    });
    return () => watching.remove();
  }, [check, onAppStateChange]);

  const confirming = useAccount((state) => Boolean(state.confirming));
  useEffect(() => {
    if (!ready) return;
    if (confirming) pages.navigate("ConfirmPhone");
    // What went wrong is said on the page it started from. Once it worked, that page is gone too.
    else if (pages.getState()?.routes.some((route) => route.name === "ConfirmPhone")) pages.dispatch(StackActions.popTo(pages.getState()?.routes.slice().reverse().find((route) => route.name !== "ConfirmPhone" && route.name !== "Recovery")?.name ?? "Welcome"));
  }, [confirming, ready]);

  useEffect(() => {
    // Whoever signs in next starts on Work.
    if (!inside) return openTab("work");
    return startUpdates();
  }, [inside]);

  useEffect(() => {
    if (locked && inside) {
      void unlock();
    }
  }, [inside, locked, unlock]);

  const diffColors = useDiffLook((state) => state.colors);

  return (
    <GestureHandlerRootView style={{ flex: 1 }}>
      <SafeAreaProvider initialMetrics={initialWindowMetrics}>
        <KeyboardProvider>
          <CallHost onCallPage={page === "Call"} onOpen={() => inside && pages.isReady() && pages.navigate("Call")}>
            <NavigationContainer
              ref={pages}
              theme={{ ...base, colors: { ...base.colors, background } }}
              onReady={() => setReady(true)}
              onStateChange={() => setPage(pages.getCurrentRoute()?.name ?? "Home")}
            >
              <StatusBar style={light ? "dark" : "light"} />
              {ready && inside && <PhoneNotices />}
              {ready && inside && <OpenedLinks />}
              {ready && settingUp && account && !stop && <OpenedCodeLink />}
              <DiffColors value={diffColors}>
              <Stack.Navigator
                layout={(props) => <PagesBeside {...props} />}
                screenLayout={(props) => <PageBeside {...props} />}
                screenOptions={({ route, navigation }) => ({ headerShown: false, ...besideOptions(beside, route, navigation) })}
              >
                {covered ? (
                  <Stack.Screen name="Stopped" component={StoppedScreen} />
                ) : !account || ended ? (
                  <>
                    {ended ? null : <Stack.Screen name="Welcome" component={WelcomeScreen} />}
                    <Stack.Screen name="SignIn" component={SignInScreen} />
                    <Stack.Screen name="CreateAccount" component={CreateAccountScreen} />
                    <Stack.Screen name="CheckEmail" component={CheckEmailScreen} options={{ gestureEnabled: false }} />
                    <Stack.Screen name="SecondFactor" component={SecondFactorScreen} />
                    <Stack.Screen name="ForgotPassword" component={ForgotPasswordScreen} />
                    <Stack.Screen name="ComputerSignIn" component={ComputerSignInScreen} />
                    <Stack.Screen name="Server" component={ServerScreen} />
                    <Stack.Screen name="ConfirmPhone" component={ConfirmPhoneScreen} options={{ gestureEnabled: false }} />
                    <Stack.Screen name="Recovery" component={RecoveryScreen} />
                  </>
                ) : settingUp ? (
                  <>
                    <Stack.Screen name="Setup" component={SetupScreen} />
                    <Stack.Screen name="ApproveSignIn" component={ApproveSignInScreen} />
                    <Stack.Screen name="ConfirmDevice" component={ConfirmDeviceScreen} />
                  </>
                ) : (
                  <>
                    <Stack.Screen name="Home" component={Home} />
                    <Stack.Screen name="Conversation" component={ConversationScreen} />
                    <Stack.Screen name="Bot" component={BotScreen} />
                    <Stack.Screen name="BotEditor" component={BotEditorScreen} />
                    <Stack.Screen name="BotPart" component={PartScreen} />
                    <Stack.Screen name="BotAutomation" component={AutomationScreen} />
                    <Stack.Screen name="BotJob" component={JobScreen} />
                    <Stack.Screen name="BotJobFile" component={JobFileScreen} />
                    <Stack.Screen name="BotGroups" component={GroupsScreen} />
                    <Stack.Screen name="BotGroup" component={GroupScreen} />
                    <Stack.Screen name="Calendar" component={StandaloneCalendarScreen} />
                    <Stack.Screen name="Overview" component={OverviewScreen} />
                    <Stack.Screen name="BackgroundTasks" component={BackgroundTasksScreen} />
                    <Stack.Screen name="Workspaces" component={WorkspacesScreen} />
                    <Stack.Screen name="Workspace" component={WorkspaceScreen} />
                    <Stack.Screen name="AddWorkspace" component={AddWorkspaceScreen} />
                    <Stack.Screen name="NewWorktree" component={NewWorktreeScreen} />
                    <Stack.Screen name="Folder" component={FolderScreen} />
                    <Stack.Screen name="WorkspaceFile" component={WorkspaceFileScreen} />
                    <Stack.Screen name="Scripts" component={ScriptsScreen} />
                    <Stack.Screen name="Cleanup" component={CleanupScreen} />
                    <Stack.Screen name="Terminal" component={TerminalScreen} />
                    <Stack.Screen name="Changes" component={ChangesScreen} />
                    <Stack.Screen name="Diff" component={DiffScreen} />
                    <Stack.Screen name="Conflict" component={ConflictScreen} />
                    <Stack.Screen name="Commits" component={CommitsScreen} />
                    <Stack.Screen name="Editor" component={EditorScreen} />
                    <Stack.Screen name="GitHistory" component={HistoryScreen} />
                    <Stack.Screen name="ProjectCommit" component={ProjectCommitScreen} />
                    <Stack.Screen name="ProjectDiff" component={ProjectDiffScreen} />
                    <Stack.Screen name="ProjectConflict" component={ProjectConflictScreen} />
                    <Stack.Screen name="GitBranches" component={BranchesScreen} />
                    <Stack.Screen name="GitRebase" component={RebaseScreen} />
                    <Stack.Screen name="GitStashes" component={StashesScreen} />
                    <Stack.Screen name="GitTags" component={TagsScreen} />
                    <Stack.Screen name="GitRemotes" component={RemotesScreen} />
                    <Stack.Screen name="GitBisect" component={BisectScreen} />
                    <Stack.Screen name="GitWorktrees" component={WorktreesScreen} />
                    <Stack.Screen name="GitSubmodules" component={SubmodulesScreen} />
                    <Stack.Screen name="GitUndo" component={UndoScreen} />
                    <Stack.Screen name="FileHistory" component={FileHistoryScreen} />
                    <Stack.Screen name="Blame" component={BlameScreen} />
                    <Stack.Screen name="Commit" component={CommitScreen} />
                    <Stack.Screen name="PullRequests" component={PullRequestsScreen} />
                    <Stack.Screen name="PullRequest" component={PullRequestScreen} />
                    <Stack.Screen name="GuidedReview" component={GuidedReviewScreen} />
                    <Stack.Screen name="Check" component={CheckScreen} />
                    <Stack.Screen name="Inbox" component={InboxScreen} />
                    <Stack.Screen name="Trackers" component={TrackersScreen} />
                    <Stack.Screen name="TrackerIssue" component={TrackerIssueScreen} />
                    <Stack.Screen name="Issues" component={IssuesScreen} />
                    <Stack.Screen name="Issue" component={IssueScreen} />
                    <Stack.Screen name="NewIssue" component={NewIssueScreen} />
                    <Stack.Screen name="Chat" component={ChatScreen} />
                    <Stack.Screen name="Call" component={CallScreen} />
                    <Stack.Screen name="Archived" component={ArchivedScreen} />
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
                    <Stack.Screen name="FileDetails" component={FileDetailsScreen} />
                    <Stack.Screen name="Place" component={PlaceScreen} />
                    <Stack.Screen name="PlacedFile" component={PlacedFileScreen} />
                    <Stack.Screen name="PickFolder" component={PickFolderScreen} options={{ animation: "slide_from_bottom" }} />
                    <Stack.Screen name="FilesOverview" component={FilesOverviewScreen} />
                    <Stack.Screen name="FilesKept" component={KeptScreen} />
                    <Stack.Screen name="FilesAlbums" component={AlbumsScreen} />
                    <Stack.Screen name="FilesMap" component={MapScreen} />
                    <Stack.Screen name="FilesDates" component={DatesScreen} />
                    <Stack.Screen name="FilesTransfers" component={TransfersScreen} />
                    <Stack.Screen name="FilesTrash" component={TrashScreen} />
                    <Stack.Screen name="FilesArchive" component={ArchiveScreen} />
                    <Stack.Screen name="FilesSizes" component={SizesScreen} />
                    <Stack.Screen name="FilesDuplicates" component={DuplicatesScreen} />
                    <Stack.Screen name="FilesCompare" component={CompareScreen} />
                    <Stack.Screen name="FilesRename" component={RenameScreen} />
                    <Stack.Screen name="FilesArrange" component={ArrangeScreen} />
                    <Stack.Screen name="FilesVersions" component={VersionsScreen} />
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
                    <Stack.Screen name="EditorAi" component={EditorAiScreen} />
                    <Stack.Screen name="StorageAccounts" component={StorageAccountsScreen} />
                    <Stack.Screen name="StorageAccount" component={StorageAccountScreen} />
                    <Stack.Screen name="Usage" component={UsageScreen} />
                    <Stack.Screen name="Notifications" component={NotificationsScreen} />
                    <Stack.Screen name="Profile" component={ProfileScreen} />
                    <Stack.Screen name="DeleteAccount" component={DeleteAccountScreen} />
                    <Stack.Screen name="Status" component={StatusScreen} />
                    <Stack.Screen name="Security" component={SecurityScreen} />
                    <Stack.Screen name="DeviceTrust" component={DeviceTrustScreen} />
                    <Stack.Screen name="Recovery" component={RecoveryScreen} />
                    <Stack.Screen name="Password" component={PasswordScreen} />
                    <Stack.Screen name="TwoFactor" component={TwoFactorScreen} />
                    <Stack.Screen name="Sessions" component={SessionsScreen} />
                    <Stack.Screen name="ApproveSignIn" component={ApproveSignInScreen} />
                    <Stack.Screen name="ConfirmDevice" component={ConfirmDeviceScreen} />
                    <Stack.Screen name="Computers" component={ComputersScreen} />
                    <Stack.Screen name="Computer" component={ComputerScreen} />
                    <Stack.Screen name="ComputerPermissions" component={ComputerPermissionsScreen} />
                    <Stack.Screen name="ComputerLog" component={ComputerLogScreen} />
                    <Stack.Screen name="ConnectComputer" component={ConnectComputerScreen} />
                    <Stack.Screen name="Appearance" component={AppearanceScreen} />
                    <Stack.Screen name="Blocked" component={BlockedScreen} />
                    <Stack.Screen name="About" component={AboutScreen} />
                    <Stack.Screen name="Accounts" component={AccountsScreen} />
                    <Stack.Screen name="Diffs" component={DiffsScreen} />
                    <Stack.Screen name="Storage" component={StorageScreen} />
                    <Stack.Screen name="Licenses" component={LicensesScreen} />
                    <Stack.Screen name="WhatsNew" component={WhatsNewScreen} />
                  </>
                )}
              </Stack.Navigator>
              </DiffColors>
              {ready && inside && <AccountNotices />}
            </NavigationContainer>
            {inside && locked ? (
              <View
                accessibilityViewIsModal
                className="absolute inset-0 items-center justify-center gap-5 bg-charcoal-bg px-8"
              >
                <MistyMark size={64} />
                <View className="items-center gap-1">
                  <Text size="title" weight="semibold" tone="bright">
                    Misty is locked
                  </Text>
                  <Text size="meta" tone="muted" className="text-center">
                    Confirm with Face ID or your passcode to return to your account.
                  </Text>
                </View>
                {lockError ? <Notice tone="error" message={lockError} /> : null}
                <Button
                  size="lg"
                  variant="primary"
                  icon={Lock}
                  label="Unlock Misty"
                  busy={unlocking}
                  onPress={() => void unlock()}
                />
              </View>
            ) : null}
          </CallHost>
        </KeyboardProvider>
      </SafeAreaProvider>
    </GestureHandlerRootView>
  );
}
