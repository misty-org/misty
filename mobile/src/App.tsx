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
import { AgentActivityMapScreen } from "./work/AgentActivityMapScreen";
import { BotScreen } from "./bots/BotScreen";
import { GroupScreen } from "./bots/GroupScreen";
import { GroupsScreen } from "./bots/GroupsScreen";
import { JobFileScreen } from "./bots/JobFileScreen";
import { JobScreen } from "./bots/JobScreen";
import { NewBotScreen } from "./bots/NewBotScreen";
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
import { HubAgentsScreen } from "./hub/HubAgentsScreen";
import { HubScreen } from "./hub/HubScreen";
import { ServerStatusScreen } from "./hub/ServerStatusScreen";
import { FileDetailsScreen } from "./library/FileDetailsScreen";
import { FileScreen } from "./library/FileScreen";
import { useAccount } from "./model/accountStore";
import { useDiffLook } from "./model/diffLook";
import "./model/forgetAccount";
import { usePresenceLock } from "./model/presenceLock";
import { useSpaces } from "./model/spaceStore";
import { startUpdates } from "./model/updates";
import { AccountNotices } from "./notices/AccountNotices";
import { PhoneNotices } from "./notices/PhoneNotices";
import { OpenedCodeLink, OpenedLinks } from "./shell/OpenedLinks";
import { ConfirmPhoneScreen } from "./onboarding/ConfirmPhoneScreen";
import { ComputerSignInScreen } from "./onboarding/ComputerSignInScreen";
import { FirstSpaceScreen } from "./onboarding/FirstSpaceScreen";
import { ForgotPasswordScreen } from "./onboarding/ForgotPasswordScreen";
import { SecondFactorScreen } from "./onboarding/SecondFactorScreen";
import { ServerScreen } from "./onboarding/ServerScreen";
import { SetupScreen } from "./onboarding/SetupScreen";
import { SignInScreen } from "./onboarding/SignInScreen";
import { StoppedScreen } from "./onboarding/StoppedScreen";
import { WelcomeScreen } from "./onboarding/WelcomeScreen";
import { AgentRulesScreen } from "./permissions/AgentRulesScreen";
import { ChangesScreen } from "./repository/ChangesScreen";
import { CheckScreen } from "./repository/CheckScreen";
import { CommitScreen, CommitsScreen } from "./repository/CommitsScreen";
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
import { FollowPage } from "./shell/FollowPage";
import { Home } from "./shell/Home";
import { openStart } from "./shell/homeTab";
import { useBeside } from "./shell/opened";
import type { Pages } from "./shell/pages";
import { useTypingEnds } from "./shell/typingEnds";
import { SharedBuildChatScreen } from "./shared/SharedBuildChatScreen";
import { SharedChatScreen } from "./shared/SharedChatScreen";
import { SharedWorkspaceScreen } from "./shared/SharedWorkspaceScreen";
import { ChannelAccessScreen } from "./spaces/ChannelAccessScreen";
import { ChannelEditorScreen } from "./spaces/ChannelEditorScreen";
import { SpacePeopleScreen } from "./spaces/SpacePeopleScreen";
import { SpaceRoleScreen } from "./spaces/SpaceRoleScreen";
import { SpaceRolesScreen } from "./spaces/SpaceRolesScreen";
import { SpaceScreen } from "./spaces/SpaceScreen";
import { TaskScreen } from "./tasks/TaskScreen";
import { TasksPage } from "@/features/tasks/TasksPage";
import { LibraryPage } from "@/features/library/LibraryPage";
import { LabelsScreen } from "./teams/LabelsScreen";
import { NewTeamScreen } from "./teams/NewTeamScreen";
import { TeamFieldScreen } from "./teams/TeamFieldScreen";
import { TeamPeopleScreen } from "./teams/TeamPeopleScreen";
import { TeamScreen } from "./teams/TeamScreen";
import { TeamTemplateScreen } from "./teams/TeamTemplateScreen";
import { TeamWorkflowScreen } from "./teams/TeamWorkflowScreen";
import { TeamsScreen } from "./teams/TeamsScreen";
import { TerminalScreen } from "./terminal/TerminalScreen";
import { UsageScreen } from "./usage/UsageScreen";
import { ArchivedScreen } from "./work/ArchivedScreen";
import { ConversationScreen } from "./work/ConversationScreen";
import { OverviewScreen } from "./work/OverviewScreen";
import { TasksScreen as BackgroundTasksScreen } from "./work/TasksScreen";
import { NewTriggerScreen } from "./automations/NewTriggerScreen";
import { ReplyDraftScreen } from "./automations/ReplyDraftScreen";
import { RunQuestionScreen } from "./automations/RunQuestionScreen";
import { TriggerScreen } from "./automations/TriggerScreen";
import { TriggersScreen } from "./automations/TriggersScreen";
import { SwarmPartScreen } from "./swarms/SwarmPartScreen";
import { SwarmScreen } from "./swarms/SwarmScreen";
import { SwarmsScreen } from "./swarms/SwarmsScreen";
import { ByItselfScreen } from "./work/chat_work/ByItselfScreen";
import { ChatPullScreen } from "./work/chat_work/ChatPullScreen";
import { MachineScreen } from "./work/chat_work/MachineScreen";
import { ProofCheckScreen } from "./work/chat_work/ProofCheckScreen";
import { ProofPictureScreen } from "./work/chat_work/ProofPictureScreen";
import { ProofScreen } from "./work/chat_work/ProofScreen";
import { AddWorkspaceScreen } from "./workspaces/AddWorkspaceScreen";
import { NewWorktreeScreen } from "./workspaces/NewWorktreeScreen";
import { CleanupScreen } from "./workspaces/CleanupScreen";
import { FolderScreen } from "./workspaces/FolderScreen";
import { ScriptsScreen } from "./workspaces/ScriptsScreen";
import { WorkspaceFileScreen } from "./workspaces/WorkspaceFileScreen";
import { WorkspaceScreen } from "./workspaces/WorkspaceScreen";
import { WorkspacesScreen } from "./workspaces/WorkspacesScreen";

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
                      <Stack.Screen name="ChatMachine" component={MachineScreen} />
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
