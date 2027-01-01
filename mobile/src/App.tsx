import { Button, DiffColors, MistyMark, Notice, Text, useThemeColor } from "@misty-ui/mobile";
import {
  DarkTheme,
  DefaultTheme,
  NavigationContainer,
  createNavigationContainerRef,
  type Route,
} from "@react-navigation/native";
import { createNativeStackNavigator } from "@react-navigation/native-stack";
import { StatusBar } from "expo-status-bar";
import { Lock } from "lucide-react-native";
import { useEffect, useState } from "react";
import { AppState, View, useColorScheme } from "react-native";
import { GestureHandlerRootView } from "react-native-gesture-handler";
import { KeyboardProvider } from "react-native-keyboard-controller";
import { SafeAreaProvider, initialWindowMetrics } from "react-native-safe-area-context";
import { AgentActivityMapScreen } from "./features/build/AgentActivityMapScreen";
import { BotScreen } from "./features/bots/BotScreen";
import { GroupScreen } from "./features/bots/GroupScreen";
import { GroupsScreen } from "./features/bots/GroupsScreen";
import { JobFileScreen } from "./features/bots/JobFileScreen";
import { JobScreen } from "./features/bots/JobScreen";
import { NewBotScreen } from "./features/bots/NewBotScreen";
import { PartScreen } from "./features/bots/PartScreen";
import { CalendarScreen } from "./features/calendar/CalendarScreen";
import { CallHost } from "./features/spaces/calls/CallHost";
import { CallScreen } from "./features/spaces/calls/CallScreen";
import { AttachmentScreen } from "./features/spaces/chats/AttachmentScreen";
import { ChatMembersScreen } from "./features/spaces/chats/ChatMembersScreen";
import { ChatMessagesScreen } from "./features/spaces/chats/ChatMessagesScreen";
import { ChatScreen } from "./features/spaces/chats/ChatScreen";
import { ThreadScreen } from "./features/spaces/chats/ThreadScreen";
import { ExtensionReposScreen } from "./features/hub/extensions/ExtensionReposScreen";
import { ExtensionScreen } from "./features/hub/extensions/ExtensionScreen";
import { ExtensionsScreen } from "./features/hub/extensions/ExtensionsScreen";
import { HubAgentsScreen } from "./features/hub/HubAgentsScreen";
import { HubScreen } from "./features/hub/HubScreen";
import { ServerStatusScreen } from "./features/hub/ServerStatusScreen";
import { FileDetailsScreen } from "./features/library/FileDetailsScreen";
import { FileScreen } from "./features/library/FileScreen";
import { useAccount } from "./state/accountStore";
import { useDiffLook } from "./state/diffLook";
import "./state/forgetAccount";
import { usePresenceLock } from "./state/presenceLock";
import { useSpaces } from "./state/spaceStore";
import { startUpdates } from "./state/updates";
import { AccountNotices } from "./features/settings/notices/AccountNotices";
import { PhoneNotices } from "./features/settings/notices/PhoneNotices";
import { OpenedCodeLink, OpenedLinks } from "./app/shell/OpenedLinks";
import { ConfirmPhoneScreen } from "./app/onboarding/ConfirmPhoneScreen";
import { ComputerSignInScreen } from "./app/onboarding/ComputerSignInScreen";
import { FirstSpaceScreen } from "./app/onboarding/FirstSpaceScreen";
import { ForgotPasswordScreen } from "./app/onboarding/ForgotPasswordScreen";
import { SecondFactorScreen } from "./app/onboarding/SecondFactorScreen";
import { ServerScreen } from "./app/onboarding/ServerScreen";
import { SetupScreen } from "./app/onboarding/SetupScreen";
import { SignInScreen } from "./app/onboarding/SignInScreen";
import { StoppedScreen } from "./app/onboarding/StoppedScreen";
import { WelcomeScreen } from "./app/onboarding/WelcomeScreen";
import { AgentRulesScreen } from "./features/account/permissions/AgentRulesScreen";
import { ChangesScreen } from "./features/build/repository/ChangesScreen";
import { CheckScreen } from "./features/build/repository/CheckScreen";
import { CommitScreen, CommitsScreen } from "./features/build/repository/CommitsScreen";
import { ConflictScreen } from "./features/build/repository/ConflictScreen";
import { DiffScreen } from "./features/build/repository/DiffScreen";
import { GuidedReviewScreen } from "./features/build/repository/GuidedReviewScreen";
import { InboxScreen } from "./features/build/repository/InboxScreen";
import { IssueScreen } from "./features/build/repository/IssueScreen";
import { IssuesScreen } from "./features/build/repository/IssuesScreen";
import { NewIssueScreen } from "./features/build/repository/NewIssueScreen";
import { PullRequestScreen } from "./features/build/repository/PullRequestScreen";
import { PullRequestsScreen } from "./features/build/repository/PullRequestsScreen";
import { TrackerIssueScreen } from "./features/build/repository/TrackerIssueScreen";
import { TrackersScreen } from "./features/build/repository/TrackersScreen";
import { AccountsScreen } from "./features/settings/AccountsScreen";
import { AboutScreen } from "./features/settings/AboutScreen";
import { AppearanceScreen } from "./features/settings/AppearanceScreen";
import { ConfirmDeviceScreen } from "./features/settings/ConfirmDeviceScreen";
import { ApproveSignInScreen } from "./features/settings/ApproveSignInScreen";
import { BlockedScreen } from "./features/settings/BlockedScreen";
import { ComputerLogScreen } from "./features/settings/ComputerLogScreen";
import { ComputerPermissionsScreen } from "./features/settings/ComputerPermissionsScreen";
import { ComputerScreen } from "./features/settings/ComputerScreen";
import { ComputersScreen } from "./features/settings/ComputersScreen";
import { ConnectComputerScreen } from "./features/settings/ConnectComputerScreen";
import { DeleteAccountScreen } from "./features/settings/DeleteAccountScreen";
import { DiffsScreen } from "./features/settings/DiffsScreen";
import { DeviceTrustScreen } from "./features/settings/DeviceTrustScreen";
import { LicensesScreen } from "./features/settings/LicensesScreen";
import { NotificationsScreen } from "./features/settings/NotificationsScreen";
import { PasswordScreen } from "./features/settings/PasswordScreen";
import { ProfileScreen } from "./features/settings/ProfileScreen";
import { RecoveryScreen } from "./features/settings/RecoveryScreen";
import { SecurityScreen } from "./features/settings/SecurityScreen";
import { SessionsScreen } from "./features/settings/SessionsScreen";
import { SettingsScreen } from "./features/settings/SettingsScreen";
import { StatusScreen } from "./features/settings/StatusScreen";
import { StorageScreen } from "./features/settings/StorageScreen";
import { TwoFactorScreen } from "./features/settings/TwoFactorScreen";
import { WhatsNewScreen } from "./features/settings/WhatsNewScreen";
import { besideOptions, PageBeside, PagesBeside } from "./app/shell/Beside";
import { FollowPage } from "./app/shell/FollowPage";
import { Home } from "./app/shell/Home";
import { openStart } from "./app/shell/homeTab";
import { useBeside } from "./app/shell/opened";
import type { Pages } from "./app/shell/pages";
import { useTypingEnds } from "./app/shell/typingEnds";
import { SharedBuildChatScreen } from "./shared/SharedBuildChatScreen";
import { SharedChatScreen } from "./shared/SharedChatScreen";
import { SharedWorkspaceScreen } from "./shared/SharedWorkspaceScreen";
import { ChannelAccessScreen } from "./features/spaces/ChannelAccessScreen";
import { ChannelEditorScreen } from "./features/spaces/ChannelEditorScreen";
import { SpacePeopleScreen } from "./features/spaces/SpacePeopleScreen";
import { SpaceRoleScreen } from "./features/spaces/SpaceRoleScreen";
import { SpaceRolesScreen } from "./features/spaces/SpaceRolesScreen";
import { SpaceScreen } from "./features/spaces/SpaceScreen";
import { TaskScreen } from "./features/tasks/TaskScreen";
import { TasksPage } from "@/features/tasks/TasksPage";
import { LibraryPage } from "@/features/library/LibraryPage";
import { LabelsScreen } from "./features/tasks/teams/LabelsScreen";
import { NewTeamScreen } from "./features/tasks/teams/NewTeamScreen";
import { TeamFieldScreen } from "./features/tasks/teams/TeamFieldScreen";
import { TeamPeopleScreen } from "./features/tasks/teams/TeamPeopleScreen";
import { TeamScreen } from "./features/tasks/teams/TeamScreen";
import { TeamTemplateScreen } from "./features/tasks/teams/TeamTemplateScreen";
import { TeamWorkflowScreen } from "./features/tasks/teams/TeamWorkflowScreen";
import { TeamsScreen } from "./features/tasks/teams/TeamsScreen";
import { TerminalScreen } from "./features/build/terminal/TerminalScreen";
import { UsageScreen } from "./features/build/usage/UsageScreen";
import { ArchivedScreen } from "./features/build/ArchivedScreen";
import { ConversationScreen } from "./features/build/ConversationScreen";
import { OverviewScreen } from "./features/build/OverviewScreen";
import { TasksScreen as BackgroundTasksScreen } from "./features/build/TasksScreen";
import { NewTriggerScreen } from "./features/automations/NewTriggerScreen";
import { ReplyDraftScreen } from "./features/automations/ReplyDraftScreen";
import { RunQuestionScreen } from "./features/automations/RunQuestionScreen";
import { TriggerScreen } from "./features/automations/TriggerScreen";
import { TriggersScreen } from "./features/automations/TriggersScreen";
import { SwarmPartScreen } from "./features/build/swarms/SwarmPartScreen";
import { SwarmScreen } from "./features/build/swarms/SwarmScreen";
import { SwarmsScreen } from "./features/build/swarms/SwarmsScreen";
import { ByItselfScreen } from "./features/build/chat_work/ByItselfScreen";
import { ChatPullScreen } from "./features/build/chat_work/ChatPullScreen";
import { ProofCheckScreen } from "./features/build/chat_work/ProofCheckScreen";
import { ProofPictureScreen } from "./features/build/chat_work/ProofPictureScreen";
import { ProofScreen } from "./features/build/chat_work/ProofScreen";
import { AddWorkspaceScreen } from "./features/build/workspaces/AddWorkspaceScreen";
import { NewWorktreeScreen } from "./features/build/workspaces/NewWorktreeScreen";
import { CleanupScreen } from "./features/build/workspaces/CleanupScreen";
import { FolderScreen } from "./features/build/workspaces/FolderScreen";
import { ScriptsScreen } from "./features/build/workspaces/ScriptsScreen";
import { WorkspaceFileScreen } from "./features/build/workspaces/WorkspaceFileScreen";
import { WorkspaceScreen } from "./features/build/workspaces/WorkspaceScreen";
import { WorkspacesScreen } from "./features/build/workspaces/WorkspacesScreen";

const Stack = createNativeStackNavigator<Pages>();
const pages = createNavigationContainerRef<Pages>();

/** Which pages exist depends on the account: getting in, setting up, or the app itself. */
export function App() {
  const background = useThemeColor("charcoal-bg");
  useTypingEnds();
  const [page, setPage] = useState<Route<string>>();
  const [ready, setReady] = useState(false);
  const beside = useBeside();
  const light = useColorScheme() === "light";
  const base = light ? DefaultTheme : DarkTheme;
  const account = useAccount((state) => state.account);
  const stop = useAccount((state) => state.stop);
  const check = useAccount((state) => state.check);
  const settingUp = useAccount((state) => state.setup.length > 0);
  const { locked, unlocking, error: lockError, onAppStateChange, unlock } = usePresenceLock();

  const ended = stop === "expired";
  const covered = Boolean(stop) && !ended;
  const inside = Boolean(account) && !stop && !settingUp;
  // Known only once the server said so. Offline, or while the list is read, the app stays as it was.
  const spaceless = useSpaces((state) => Boolean(state.none)) && inside;
  const open = ready && inside && !spaceless;

  useEffect(() => {
    const look = () => void check().catch(() => undefined);
    look();
    const watching = AppState.addEventListener("change", (nextState) => {
      onAppStateChange(nextState, Boolean(useAccount.getState().account));
      if (nextState === "active") look();
    });
    return () => watching.remove();
  }, [check, onAppStateChange]);

  const unconfirmed = useAccount((state) => state.unconfirmed);
  useEffect(() => {
    // Whoever signs in next starts on the first page.
    if (!inside) {
      openStart();
      return;
    }
    return startUpdates();
    // Once this phone is confirmed there is more to follow.
  }, [inside, unconfirmed]);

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
          <CallHost
            onCallPage={page?.name === "Call"}
            onOpen={() => inside && !spaceless && pages.isReady() && pages.navigate("Call")}
          >
            <NavigationContainer
              ref={pages}
              theme={{ ...base, colors: { ...base.colors, background } }}
              onReady={() => setReady(true)}
              onStateChange={() => setPage(pages.getCurrentRoute())}
            >
              <StatusBar style={light ? "dark" : "light"} />
              {open && <PhoneNotices />}
              {open && <OpenedLinks />}
              {open && <FollowPage route={page} />}
              {ready && (settingUp || spaceless) && account && !stop && <OpenedCodeLink />}
              <DiffColors value={diffColors}>
                <Stack.Navigator
                  layout={(props) => <PagesBeside {...props} />}
                  screenLayout={(props) => <PageBeside {...props} />}
                  screenOptions={({ route, navigation }) => ({
                    headerShown: false,
                    ...besideOptions(beside, route, navigation),
                  })}
                >
                  {covered ? (
                    <Stack.Screen name="Stopped" component={StoppedScreen} />
                  ) : !account || ended ? (
                    <>
                      {ended ? null : <Stack.Screen name="Welcome" component={WelcomeScreen} />}
                      <Stack.Screen name="SignIn" component={SignInScreen} />
                      <Stack.Screen name="SecondFactor" component={SecondFactorScreen} />
                      <Stack.Screen name="ForgotPassword" component={ForgotPasswordScreen} />
                      <Stack.Screen name="ComputerSignIn" component={ComputerSignInScreen} />
                      <Stack.Screen name="Server" component={ServerScreen} />
                    </>
                  ) : settingUp ? (
                    <>
                      <Stack.Screen name="Setup" component={SetupScreen} />
                      <Stack.Screen name="ApproveSignIn" component={ApproveSignInScreen} />
                      <Stack.Screen name="ConfirmDevice" component={ConfirmDeviceScreen} />
                      <Stack.Screen name="TwoFactor" component={TwoFactorScreen} />
                    </>
                  ) : spaceless ? (
                    <>
                      {/* The app has these too. With a key of their own, one that is open doesn't stay without Home under it. */}
                      <Stack.Screen name="FirstSpace" component={FirstSpaceScreen} />
                      <Stack.Screen
                        name="ApproveSignIn"
                        navigationKey="first-space"
                        component={ApproveSignInScreen}
                      />
                      <Stack.Screen
                        name="ConfirmDevice"
                        navigationKey="first-space"
                        component={ConfirmDeviceScreen}
                      />
                      <Stack.Screen
                        name="TwoFactor"
                        navigationKey="first-space"
                        component={TwoFactorScreen}
                      />
                    </>
                  ) : (
                    <>
                      <Stack.Screen name="Home" component={Home} />
                      <Stack.Screen name="Conversation" component={ConversationScreen} />
                      <Stack.Screen name="Bot" component={BotScreen} />
                      <Stack.Screen name="NewBot" component={NewBotScreen} />
                      <Stack.Screen name="BotPart" component={PartScreen} />
                      <Stack.Screen name="BotJob" component={JobScreen} />
                      <Stack.Screen name="BotJobFile" component={JobFileScreen} />
                      <Stack.Screen name="BotGroups" component={GroupsScreen} />
                      <Stack.Screen name="BotGroup" component={GroupScreen} />
                      <Stack.Screen name="Overview" component={OverviewScreen} />
                      <Stack.Screen name="BackgroundTasks" component={BackgroundTasksScreen} />
                      <Stack.Screen name="ChatProof" component={ProofScreen} />
                      <Stack.Screen name="ProofCheck" component={ProofCheckScreen} />
                      <Stack.Screen name="ProofPicture" component={ProofPictureScreen} />
                      <Stack.Screen name="ChatPull" component={ChatPullScreen} />
                      <Stack.Screen name="ByItself" component={ByItselfScreen} />
                      <Stack.Screen name="Triggers" component={TriggersScreen} />
                      <Stack.Screen name="NewTrigger" component={NewTriggerScreen} />
                      <Stack.Screen name="Trigger" component={TriggerScreen} />
                      <Stack.Screen name="RunQuestion" component={RunQuestionScreen} />
                      <Stack.Screen name="ReplyDraft" component={ReplyDraftScreen} />
                      <Stack.Screen name="Swarms" component={SwarmsScreen} />
                      <Stack.Screen name="Swarm" component={SwarmScreen} />
                      <Stack.Screen name="SwarmPart" component={SwarmPartScreen} />
                      <Stack.Screen name="AgentActivityMap" component={AgentActivityMapScreen} />
                      <Stack.Screen name="SharedWorkspace" component={SharedWorkspaceScreen} />
                      <Stack.Screen name="SharedChat" component={SharedChatScreen} />
                      <Stack.Screen name="SharedBuildChat" component={SharedBuildChatScreen} />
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
                      <Stack.Screen name="Tasks" component={TasksPage} />
                    <Stack.Screen name="Library" component={LibraryPage} />
                    <Stack.Screen name="Teams" component={TeamsScreen} />
                      <Stack.Screen name="NewTeam" component={NewTeamScreen} />
                      <Stack.Screen name="Team" component={TeamScreen} />
                      <Stack.Screen name="TeamPeople" component={TeamPeopleScreen} />
                      <Stack.Screen name="TeamWorkflow" component={TeamWorkflowScreen} />
                      <Stack.Screen name="TeamField" component={TeamFieldScreen} />
                      <Stack.Screen name="TeamTemplate" component={TeamTemplateScreen} />
                      <Stack.Screen name="Labels" component={LabelsScreen} />
                      <Stack.Screen name="File" component={FileScreen} />
                      <Stack.Screen name="FileDetails" component={FileDetailsScreen} />
                      <Stack.Screen name="Settings" component={SettingsScreen} />
                      <Stack.Screen name="Attachment" component={AttachmentScreen} />
                      <Stack.Screen name="Space" component={SpaceScreen} />
                      <Stack.Screen name="SpacePeople" component={SpacePeopleScreen} />
                      <Stack.Screen name="SpaceRoles" component={SpaceRolesScreen} />
                      <Stack.Screen name="SpaceRole" component={SpaceRoleScreen} />
                      <Stack.Screen name="ChannelEditor" component={ChannelEditorScreen} />
                      <Stack.Screen name="ChannelAccess" component={ChannelAccessScreen} />
                      <Stack.Screen name="Calendar" component={CalendarScreen} />
                      <Stack.Screen name="Hub" component={HubScreen} />
                      <Stack.Screen name="HubAgents" component={HubAgentsScreen} />
                      <Stack.Screen name="ServerStatus" component={ServerStatusScreen} />
                      <Stack.Screen name="AgentRules" component={AgentRulesScreen} />
                      <Stack.Screen name="Extensions" component={ExtensionsScreen} />
                      <Stack.Screen name="Extension" component={ExtensionScreen} />
                      <Stack.Screen name="ExtensionRepos" component={ExtensionReposScreen} />
                      <Stack.Screen name="Usage" component={UsageScreen} />
                      <Stack.Screen name="Notifications" component={NotificationsScreen} />
                      <Stack.Screen name="Profile" component={ProfileScreen} />
                      <Stack.Screen name="DeleteAccount" component={DeleteAccountScreen} />
                      <Stack.Screen name="Status" component={StatusScreen} />
                      <Stack.Screen name="Security" component={SecurityScreen} />
                      <Stack.Screen name="DeviceTrust" component={DeviceTrustScreen} />
                      <Stack.Screen name="ConfirmPhone" component={ConfirmPhoneScreen} />
                      <Stack.Screen
                        name="ComputerSignIn"
                        navigationKey="inside"
                        component={ComputerSignInScreen}
                      />
                      <Stack.Screen name="Recovery" component={RecoveryScreen} />
                      <Stack.Screen name="Password" component={PasswordScreen} />
                      <Stack.Screen name="TwoFactor" component={TwoFactorScreen} />
                      <Stack.Screen name="Sessions" component={SessionsScreen} />
                      <Stack.Screen name="ApproveSignIn" component={ApproveSignInScreen} />
                      <Stack.Screen name="ConfirmDevice" component={ConfirmDeviceScreen} />
                      <Stack.Screen name="Computers" component={ComputersScreen} />
                      <Stack.Screen name="Computer" component={ComputerScreen} />
                      <Stack.Screen
                        name="ComputerPermissions"
                        component={ComputerPermissionsScreen}
                      />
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
