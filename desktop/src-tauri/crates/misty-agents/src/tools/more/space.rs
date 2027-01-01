//! What an agent does in a Space and among its owner's own things on Misty's server, beside the first commands for
//! channels, tasks and files. Each one is a single request, so it is a row in `SPECS`, and in `request` where it goes.

use reqwest::Method;
use serde_json::{json, Value};

use super::row;
use crate::tools::action_id::ActionId;
use crate::tools::catalog::{ActionExecution, ActionHome, ActionSpec, Permission, ReadSensitivity};
use crate::tools::permits::{Page, READ};

steps! {
    /// Every step the server does with one request.
    SpaceStep {
        Create => ("spaces", "create"),
        Leave => ("spaces", "leave"),
        BansList => ("spaces", "bans_list"),
        InvitesList => ("spaces", "invites_list"),
        InviteResend => ("spaces", "invite_resend"),
        InviteLinksList => ("spaces", "invite_links_list"),
        InviteLinkCreate => ("spaces", "invite_link_create"),
        InviteLinkDelete => ("spaces", "invite_link_delete"),
        JoinRequestsList => ("spaces", "join_requests_list"),
        JoinRequestAnswer => ("spaces", "join_request_answer"),
        PinsList => ("spaces", "pins_list"),
        ThreadsList => ("spaces", "threads_list"),
        ThreadCreate => ("spaces", "thread_create"),
        ThreadUpdate => ("spaces", "thread_update"),
        ThreadFollow => ("spaces", "thread_follow"),
        PostsList => ("spaces", "posts_list"),
        MessageForward => ("spaces", "message_forward"),
        MessageUnread => ("spaces", "message_unread"),
        MessagesAround => ("spaces", "messages_around"),
        ReadAll => ("spaces", "read_all"),
        PollCreate => ("spaces", "poll_create"),
        PollVote => ("spaces", "poll_vote"),
        PollClose => ("spaces", "poll_close"),
        PollDelete => ("spaces", "poll_delete"),
        EventsList => ("spaces", "events_list"),
        EventCreate => ("spaces", "event_create"),
        EventRsvp => ("spaces", "event_rsvp"),
        EventDelete => ("spaces", "event_delete"),
        EmojiList => ("spaces", "emoji_list"),
        EmojiDelete => ("spaces", "emoji_delete"),
        StickersList => ("spaces", "stickers_list"),
        AuditLog => ("spaces", "audit_log"),
        Analytics => ("spaces", "analytics"),
        AutomodList => ("spaces", "automod_list"),
        AutomodSave => ("spaces", "automod_save"),
        AutomodDelete => ("spaces", "automod_delete"),
        WelcomeGet => ("spaces", "welcome_get"),
        WelcomeSet => ("spaces", "welcome_set"),
        OnboardingGet => ("spaces", "onboarding_get"),
        OnboardingSet => ("spaces", "onboarding_set"),
        RoleDuplicate => ("spaces", "role_duplicate"),
        RoleOrder => ("spaces", "role_order"),
        ChannelDuplicate => ("spaces", "channel_duplicate"),
        ChannelPlace => ("spaces", "channel_place"),
        ChannelJoin => ("spaces", "channel_join"),
        ChannelLinksList => ("spaces", "channel_links_list"),
        ChannelLinkAdd => ("spaces", "channel_link_add"),
        ChannelLinkDelete => ("spaces", "channel_link_delete"),
        SharedMedia => ("spaces", "shared_media"),
        VoiceStatus => ("spaces", "voice_status"),
        StatusGet => ("me", "status_get"),
        StatusSet => ("me", "status_set"),
        SavedList => ("me", "saved_list"),
        SavedAdd => ("me", "saved_add"),
        SavedRemove => ("me", "saved_remove"),
        ScheduledList => ("me", "scheduled_list"),
        ScheduledCreate => ("me", "scheduled_create"),
        ScheduledUpdate => ("me", "scheduled_update"),
        ScheduledDelete => ("me", "scheduled_delete"),
        ScheduledSendNow => ("me", "scheduled_send_now"),
        RemindersList => ("me", "reminders_list"),
        ReminderAdd => ("me", "reminder_add"),
        ReminderDelete => ("me", "reminder_delete"),
        UnreadList => ("me", "unread_list"),
        WaitingList => ("me", "waiting_list"),
        NotificationsGet => ("me", "notifications_get"),
        NotificationsSet => ("me", "notifications_set"),
        Search => ("me", "search"),
        MemberAdd => ("teams", "member_add"),
        MemberSet => ("teams", "member_set"),
        MemberRemove => ("teams", "member_remove"),
        CycleUpdate => ("teams", "cycle_update"),
        CycleDays => ("teams", "cycle_days"),
        ProjectUpdateEdit => ("teams", "project_update_edit"),
        ProjectUpdateDelete => ("teams", "project_update_delete"),
        CommentReact => ("teams", "comment_react"),
        FavoritesList => ("teams", "favorites_list"),
        FavoritesSet => ("teams", "favorites_set"),
        InboxList => ("teams", "inbox_list"),
        InboxRead => ("teams", "inbox_read"),
        InboxArchive => ("teams", "inbox_archive"),
        InboxRestore => ("teams", "inbox_restore"),
        LabelMerge => ("teams", "label_merge"),
        ResourcesList => ("teams", "resources_list"),
        ResourceAdd => ("teams", "resource_add"),
        ResourceDelete => ("teams", "resource_delete"),
        ViewsList => ("teams", "views_list"),
        ViewSave => ("teams", "view_save"),
        ViewDelete => ("teams", "view_delete"),
        TaskSubscribe => ("teams", "task_subscribe"),
        TaskRemind => ("teams", "task_remind"),
        TaskHistory => ("teams", "task_history"),
        CommentsAdd => ("library", "comments_add"),
        CalendarSettingsGet => ("calendar", "settings_get"),
        CalendarSettings => ("calendar", "settings_update"),
        BotJobStop => ("bots", "job_stop"),
        BotGroupsList => ("bots", "groups_list"),
        BotGroupCreate => ("bots", "group_create"),
        BotGroupUpdate => ("bots", "group_update"),
        BotGroupArchive => ("bots", "group_archive"),
    }
}

/// Something of the owner's own, in no Space.
const fn mine(step: SpaceStep, title: &'static str, summary: &'static str) -> ActionSpec {
    row(
        ActionId::SpaceStep(step),
        step.names(),
        title,
        summary,
        ActionHome::Host,
        ActionExecution::HostServer,
    )
}

/// Looks at something of a Space's page.
const fn sees(
    step: SpaceStep,
    page: Page,
    what: ReadSensitivity,
    title: &'static str,
    summary: &'static str,
) -> ActionSpec {
    mine(step, title, summary)
        .looks(what)
        .for_bots()
        .under(Permission::Rule(page, READ))
}

/// Changes something the people of a Space have together.
const fn changes(
    step: SpaceStep,
    page: Page,
    rule: &'static str,
    title: &'static str,
    summary: &'static str,
) -> ActionSpec {
    mine(step, title, summary)
        .for_bots()
        .in_space()
        .under(Permission::Rule(page, rule))
}

/// Says something to the people of a Space under the owner's name.
const fn says(
    step: SpaceStep,
    page: Page,
    title: &'static str,
    summary: &'static str,
) -> ActionSpec {
    mine(step, title, summary)
        .for_bots()
        .says_for_owner()
        .in_space()
        .under(Permission::Rule(page, READ))
}

/// Changes what the owner alone has in a Space, such as what is read.
const fn keeps(
    step: SpaceStep,
    page: Page,
    rule: &'static str,
    title: &'static str,
    summary: &'static str,
) -> ActionSpec {
    mine(step, title, summary)
        .for_bots()
        .repeats()
        .under(Permission::Rule(page, rule))
}

#[rustfmt::skip]
pub(super) const SPECS: &[ActionSpec] = {
    use Page::{Bots, Calendar, Library, Social, Tasks};
    use ReadSensitivity::{Outside, Private};
    use SpaceStep::*;
    &[
        mine(Create, "Create Space", "Make a new Space that the owner has").takes(&["name", "template"], &["name"]),
        mine(Leave, "Leave Space", "Leave a Space for the owner. Coming back takes an invitation").in_space().loses_for_good().under(Permission::Rule(Social, "organize")).takes(&["spaceId"], &["spaceId"]),
        sees(BansList, Social, Private, "List bans", "List who is banned from a Space, and why").takes(&["spaceId"], &["spaceId"]),
        sees(InvitesList, Social, Private, "List invitations", "List the invitations to a Space that nobody answered yet").takes(&["spaceId"], &["spaceId"]),
        mine(InviteResend, "Send invitation again", "Send the email of an invitation again").for_bots().says_for_owner().under(Permission::Rule(Social, READ)).takes(&["spaceId", "inviteId"], &["spaceId", "inviteId"]),
        sees(InviteLinksList, Social, Private, "List invite links", "List the links that let people into a Space").takes(&["spaceId"], &["spaceId"]),
        mine(InviteLinkCreate, "Create invite link", "Make a link that lets people into a Space").for_bots().says_for_owner().under(Permission::Rule(Social, READ)).takes(&["spaceId", "maxUses", "expiresInHours"], &["spaceId"]),
        changes(InviteLinkDelete, Social, "organize", "Delete invite link", "End a link that lets people into a Space").takes(&["spaceId", "linkId"], &["spaceId", "linkId"]),
        sees(JoinRequestsList, Social, Private, "List join requests", "List who asks to join a Space").takes(&["spaceId"], &["spaceId"]),
        changes(JoinRequestAnswer, Social, "organize", "Answer join request", "Let someone who asked into a Space, or turn them down").takes(&["spaceId", "userId", "approve"], &["spaceId", "userId", "approve"]),
        sees(PinsList, Social, Outside, "List pinned messages", "Read the pinned messages of a channel").takes(&["spaceId", "channelId"], &["spaceId", "channelId"]),
        sees(ThreadsList, Social, Outside, "List threads", "List the threads of a channel, or without one the open threads the owner follows in the Space").takes(&["spaceId", "channelId", "includeClosed", "limit"], &["spaceId"]),
        says(ThreadCreate, Social, "Start thread", "Start a thread with a name in a channel as the owner, on a message that is there or with a first message. In a forum it is a post").takes(&["spaceId", "channelId", "messageId", "name", "text", "tagIds", "requestId"], &["spaceId", "channelId", "name"]),
        changes(ThreadUpdate, Social, "organize", "Change thread", "Rename, close, lock or open a thread, or say when it closes by itself").repeats().takes(&["spaceId", "threadRootId", "name", "state", "autoCloseHours"], &["spaceId", "threadRootId"]),
        keeps(ThreadFollow, Social, "organize", "Follow or mute thread", "Follow or mute a thread for the owner, or stop it").takes(&["spaceId", "threadRootId", "op"], &["spaceId", "threadRootId", "op"]),
        sees(PostsList, Social, Outside, "List forum posts", "List the posts of a forum channel").takes(&["spaceId", "channelId", "sort", "tag", "query", "includeClosed", "limit"], &["spaceId", "channelId"]),
        says(MessageForward, Social, "Forward message", "Forward a message to another channel of the same Space as the owner").takes(&["spaceId", "messageId", "toChannelId", "note", "requestId"], &["spaceId", "messageId", "toChannelId"]),
        keeps(MessageUnread, Social, "organize", "Mark message unread", "Mark a message and what came after it as unread for the owner").takes(&["spaceId", "messageId"], &["spaceId", "messageId"]),
        sees(MessagesAround, Social, Outside, "Read around message", "Read a message with the ones before and after it").takes(&["spaceId", "messageId", "limit"], &["spaceId", "messageId"]),
        keeps(ReadAll, Social, "organize", "Mark everything read", "Mark every channel of a Space, or of one category, as read for the owner").takes(&["spaceId", "categoryId"], &["spaceId"]),
        says(PollCreate, Social, "Create poll", "Post a poll in a channel as the owner").takes(&["spaceId", "channelId", "threadRootId", "question", "options", "allowMultiple", "endsAt", "requestId"], &["spaceId", "channelId", "question", "options"]),
        says(PollVote, Social, "Vote in poll", "Vote in a poll as the owner").repeats().takes(&["spaceId", "pollId", "optionIds"], &["spaceId", "pollId", "optionIds"]),
        changes(PollClose, Social, "organize", "Close poll", "End the voting of a poll").repeats().takes(&["spaceId", "pollId"], &["spaceId", "pollId"]),
        changes(PollDelete, Social, "organize", "Delete poll", "Delete a poll with its message and votes").loses_for_good().takes(&["spaceId", "pollId"], &["spaceId", "pollId"]),
        sees(EventsList, Social, Outside, "List Space events", "List the coming events of a Space and how many take part").takes(&["spaceId"], &["spaceId"]),
        says(EventCreate, Social, "Create Space event", "Post an event in a channel as the owner. People answer whether they come").takes(&["spaceId", "channelId", "title", "description", "location", "startsAt", "endsAt", "requestId"], &["spaceId", "channelId", "title", "startsAt"]),
        says(EventRsvp, Social, "Answer event", "Say whether the owner comes to an event. Going puts it on their calendar").repeats().takes(&["spaceId", "eventId", "status"], &["spaceId", "eventId", "status"]),
        changes(EventDelete, Social, "organize", "Delete Space event", "Delete an event with its message, and take it off everyone's calendar").loses_for_good().takes(&["spaceId", "eventId"], &["spaceId", "eventId"]),
        sees(EmojiList, Social, Private, "List custom emoji", "List a Space's own emoji").takes(&["spaceId"], &["spaceId"]),
        changes(EmojiDelete, Social, "organize", "Delete custom emoji", "Delete one of a Space's own emoji").loses_for_good().takes(&["spaceId", "emojiId"], &["spaceId", "emojiId"]),
        sees(StickersList, Social, Private, "List stickers", "List a Space's own stickers").takes(&["spaceId"], &["spaceId"]),
        sees(AuditLog, Social, Private, "Read audit log", "Read who changed what in a Space").takes(&["spaceId", "userId", "category", "action", "before", "limit"], &["spaceId"]),
        sees(Analytics, Social, Private, "Read Space activity", "Read how many people write in a Space, and where").takes(&["spaceId"], &["spaceId"]),
        sees(AutomodList, Social, Private, "List moderation rules", "List the rules that check a Space's messages by themselves").takes(&["spaceId"], &["spaceId"]),
        changes(AutomodSave, Social, "organize", "Save moderation rule", "Make a rule that checks messages, or replace one with ruleId. What is left out is off, so read the rule first. It needs at least one of block, alertChannelId and timeoutSeconds").takes(&["spaceId", "ruleId", "name", "enabled", "trigger", "keywords", "mentionLimit", "spamCount", "spamWindowSeconds", "checkProfiles", "block", "alertChannelId", "timeoutSeconds"], &["spaceId", "name", "enabled", "trigger"]),
        changes(AutomodDelete, Social, "organize", "Delete moderation rule", "Delete a rule that checks a Space's messages").loses_for_good().takes(&["spaceId", "ruleId"], &["spaceId", "ruleId"]),
        sees(WelcomeGet, Social, Outside, "Read welcome", "Read the welcome message and the first steps a Space shows new people").takes(&["spaceId"], &["spaceId"]),
        changes(WelcomeSet, Social, "organize", "Set welcome", "Replace the welcome message and the first steps a Space shows new people").says_for_owner().in_space().repeats().takes(&["spaceId", "text", "checklist"], &["spaceId", "text", "checklist"]),
        sees(OnboardingGet, Social, Outside, "Read onboarding", "Read the questions a Space asks new people").takes(&["spaceId"], &["spaceId"]),
        changes(OnboardingSet, Social, "organize", "Set onboarding", "Replace the questions a Space asks new people. Their answers join channels and give roles").says_for_owner().in_space().repeats().takes(&["spaceId", "questions"], &["spaceId", "questions"]),
        changes(RoleDuplicate, Social, "organize", "Duplicate role", "Make a role like one that is there").takes(&["spaceId", "roleId"], &["spaceId", "roleId"]),
        changes(RoleOrder, Social, "organize", "Order roles", "Put the roles of a Space in an order, the highest first").repeats().takes(&["spaceId", "roleIds"], &["spaceId", "roleIds"]),
        changes(ChannelDuplicate, Social, "organize", "Duplicate channel", "Make an empty channel set up like one that is there").takes(&["spaceId", "channelId", "title"], &["spaceId", "channelId"]),
        changes(ChannelPlace, Social, "organize", "Move channel", "Move a channel to a category or to another place in it").repeats().takes(&["spaceId", "channelId", "categoryId", "afterId"], &["spaceId", "channelId"]),
        changes(ChannelJoin, Social, "organize", "Join channel", "Join an open channel for the owner").repeats().takes(&["spaceId", "channelId"], &["spaceId", "channelId"]),
        sees(ChannelLinksList, Social, Outside, "List channel links", "List the links, files and tasks kept at the top of a channel").takes(&["spaceId", "channelId"], &["spaceId", "channelId"]),
        says(ChannelLinkAdd, Social, "Add channel link", "Keep a link, a Library file or a task at the top of a channel").takes(&["spaceId", "channelId", "kind", "label", "url", "targetId"], &["spaceId", "channelId", "kind"]),
        changes(ChannelLinkDelete, Social, "organize", "Remove channel link", "Take a link from the top of a channel").takes(&["spaceId", "linkId"], &["spaceId", "linkId"]),
        sees(SharedMedia, Social, Outside, "List shared files", "List the files and links people sent in a channel").takes(&["spaceId", "channelId", "kind", "query", "userId", "limit", "offset"], &["spaceId", "channelId"]),
        says(VoiceStatus, Social, "Set voice channel status", "Say what a voice channel is about right now").repeats().takes(&["spaceId", "channelId", "text"], &["spaceId", "channelId", "text"]),

        mine(StatusGet, "Read own status", "Read the status the owner chose").looks(Private),
        mine(StatusSet, "Set own status", "Change the status people see beside the owner's name. What is left out stays").says_for_owner().repeats().takes(&["status", "text", "emoji", "until"], &[]),
        mine(SavedList, "List saved messages", "List the messages the owner saved for later").looks(Outside),
        keeps(SavedAdd, Social, "organize", "Save message", "Save a message for the owner to find again").chat_only().takes(&["spaceId", "messageId", "note"], &["spaceId", "messageId"]),
        mine(SavedRemove, "Remove saved message", "Take a message off the owner's saved ones").repeats().takes(&["messageId"], &["messageId"]),
        mine(ScheduledList, "List scheduled messages", "List the messages that are sent for the owner later").looks(Private).takes(&["spaceId"], &[]),
        says(ScheduledCreate, Social, "Schedule message", "Write a chat message that is sent as the owner at a set time").chat_only().takes(&["spaceId", "channelId", "text", "sendAt", "threadRootId", "replyToMessageId", "silent", "requestId"], &["spaceId", "channelId", "text", "sendAt"]),
        says(ScheduledUpdate, Social, "Change scheduled message", "Change the words or the time of a message that isn't sent yet").chat_only().repeats().takes(&["spaceId", "scheduledId", "text", "sendAt"], &["spaceId", "scheduledId"]),
        keeps(ScheduledDelete, Social, "organize", "Delete scheduled message", "Take back a message that isn't sent yet").chat_only().takes(&["spaceId", "scheduledId"], &["spaceId", "scheduledId"]),
        says(ScheduledSendNow, Social, "Send scheduled message now", "Send a scheduled message right away").chat_only().takes(&["spaceId", "scheduledId"], &["spaceId", "scheduledId"]),
        mine(RemindersList, "List message reminders", "List the messages the owner is reminded of").looks(Outside),
        keeps(ReminderAdd, Social, "organize", "Remind of message", "Remind the owner of a message at a set time").chat_only().takes(&["spaceId", "messageId", "note", "remindAt"], &["spaceId", "messageId", "remindAt"]),
        mine(ReminderDelete, "Delete message reminder", "Take back a reminder of a message").repeats().takes(&["reminderId"], &["reminderId"]),
        mine(UnreadList, "List unread channels", "List the channels with unread messages in every Space, with the newest message of each").looks(Outside),
        mine(WaitingList, "List what waits", "List what waits for the owner: what agents ask, and Bot jobs that ended. Only the owner answers").looks(Private),
        mine(NotificationsGet, "Read notification settings", "Read which messages notify the owner, per Space and channel, and the quiet hours").looks(Private),
        mine(NotificationsSet, "Change notification settings", "Change which messages notify the owner. With spaceId, and channelId for one channel, level and mute are for that place, and replace what was set for it. What else is left out stays").repeats().takes(&["spaceId", "channelId", "level", "muted", "mutedUntil", "defaultLevel", "quietHours", "quietFrom", "quietTo", "timezone"], &[]),
        mine(Search, "Search messages everywhere", "Search the messages of every Space the owner is in, or of one").looks(Outside).takes(&["query", "spaceId", "limit"], &["query"]),

        // A Bot's card can keep it to certain teams, which is checked by the team, task or project it names. What names none
        // of them is for chats only.
        changes(MemberAdd, Tasks, "organize", "Add team member", "Add someone of the Space to a team").repeats().takes(&["spaceId", "teamId", "userId", "role"], &["spaceId", "teamId", "userId"]),
        changes(MemberSet, Tasks, "organize", "Change team member", "Change what someone is in a team").repeats().takes(&["spaceId", "teamId", "userId", "role"], &["spaceId", "teamId", "userId", "role"]),
        changes(MemberRemove, Tasks, "organize", "Remove team member", "Take someone out of a team. They stay in the Space").takes(&["spaceId", "teamId", "userId"], &["spaceId", "teamId", "userId"]),
        changes(CycleUpdate, Tasks, "organize", "Change cycle", "Change the name, description or last day of a cycle. The ones after it move along").repeats().chat_only().takes(&["spaceId", "cycleId", "name", "description", "endsOn"], &["spaceId", "cycleId"]),
        sees(CycleDays, Tasks, Private, "Read cycle progress", "Read how much of a cycle was done on each of its days").chat_only().takes(&["spaceId", "cycleId"], &["spaceId", "cycleId"]),
        says(ProjectUpdateEdit, Tasks, "Edit project status update", "Replace the health and the words of a status update the owner wrote").repeats().chat_only().takes(&["spaceId", "updateId", "health", "body"], &["spaceId", "updateId", "health", "body"]),
        changes(ProjectUpdateDelete, Tasks, "edit", "Delete project status update", "Delete a status update of a project").loses_for_good().chat_only().takes(&["spaceId", "updateId"], &["spaceId", "updateId"]),
        says(CommentReact, Tasks, "React to task comment", "Add an emoji reaction to a task comment as the owner, or take it back with on false").repeats().chat_only().takes(&["spaceId", "commentId", "emoji", "on"], &["spaceId", "commentId", "emoji", "on"]),
        sees(FavoritesList, Tasks, Private, "List task favorites", "List what the owner keeps at the top of Tasks").chat_only().takes(&["spaceId"], &["spaceId"]),
        keeps(FavoritesSet, Tasks, "edit", "Set task favorites", "Replace what the owner keeps at the top of Tasks. Read it first and send the whole list back").chat_only().takes(&["spaceId", "favorites"], &["spaceId", "favorites"]),
        sees(InboxList, Tasks, Outside, "List task notifications", "List what happened to the tasks and projects the owner follows").chat_only().takes(&["spaceId"], &["spaceId"]),
        keeps(InboxRead, Tasks, "edit", "Mark task notifications", "Mark one task notification as read or unread, or hide it until later. Without itemId all of them are marked as read").chat_only().takes(&["spaceId", "itemId", "read", "snoozedUntil"], &["spaceId"]),
        keeps(InboxArchive, Tasks, "edit", "Clear task notifications", "Clear one task notification, or all of them with all true").chat_only().takes(&["spaceId", "itemId", "all"], &["spaceId"]),
        keeps(InboxRestore, Tasks, "edit", "Bring task notifications back", "Bring cleared task notifications back").chat_only().takes(&["spaceId", "itemIds"], &["spaceId", "itemIds"]),
        changes(LabelMerge, Tasks, "organize", "Merge task labels", "Put another label on everything that has this one, and delete this one").loses_for_good().chat_only().takes(&["spaceId", "labelId", "intoLabelId"], &["spaceId", "labelId", "intoLabelId"]),
        sees(ResourcesList, Tasks, Outside, "List task resources", "List the links kept with teams and projects").chat_only().takes(&["spaceId"], &["spaceId"]),
        changes(ResourceAdd, Tasks, "edit", "Add task resource", "Keep a link with a team or a project").chat_only().takes(&["spaceId", "teamId", "projectId", "url", "title"], &["spaceId", "url"]),
        changes(ResourceDelete, Tasks, "edit", "Remove task resource", "Take away a link kept with a team or a project").chat_only().takes(&["spaceId", "resourceId"], &["spaceId", "resourceId"]),
        sees(ViewsList, Tasks, Private, "List task views", "List the saved views of tasks and projects").chat_only().takes(&["spaceId"], &["spaceId"]),
        changes(ViewSave, Tasks, "edit", "Save task view", "Save a view of tasks or projects, or change one with viewId").chat_only().takes(&["spaceId", "viewId", "teamId", "projectId", "kind", "name", "description", "icon", "tone", "shared", "config", "revision"], &["spaceId"]),
        changes(ViewDelete, Tasks, "edit", "Delete task view", "Delete a saved view. The tasks in it stay").loses_for_good().chat_only().takes(&["spaceId", "viewId"], &["spaceId", "viewId"]),
        changes(TaskSubscribe, Tasks, "edit", "Follow task", "Let the owner, or a teammate, hear what happens to a task, or stop it").repeats().takes(&["spaceId", "taskId", "userId", "subscribed"], &["spaceId", "taskId", "subscribed"]),
        keeps(TaskRemind, Tasks, "edit", "Remind of task", "Remind the owner of a task at a set time").takes(&["spaceId", "taskId", "until"], &["spaceId", "taskId", "until"]),
        sees(TaskHistory, Tasks, Outside, "Read earlier task texts", "Read the earlier descriptions of a task").takes(&["spaceId", "taskId"], &["spaceId", "taskId"]),

        says(CommentsAdd, Library, "Comment on document", "Start a comment thread on a Library page, document, sheet, slides, canvas or HTML file as the owner").under(Permission::Rule(Library, "edit")).takes(&["spaceId", "artifactId", "body", "anchor", "mentions", "requestId"], &["spaceId", "artifactId", "body"]),

        mine(CalendarSettingsGet, "Read calendar settings", "Read the owner's time zone, working hours, longest work session and usual reminder").looks(Private).for_bots().by_private_rule().under(Permission::Rule(Calendar, READ)),
        mine(CalendarSettings, "Change calendar settings", "Replace the owner's time zone, working hours, longest work session and usual reminder. Read them first with calendar_settings_get").repeats().by_private_rule().under(Permission::Rule(Calendar, "plan")).takes(&["timezone", "usableHours", "maxSessionMinutes", "reminderMinutes"], &["timezone", "usableHours", "maxSessionMinutes", "reminderMinutes"]),

        mine(BotJobStop, "Stop Bot job", "Stop a job of one of the owner's Bots").repeats().under(Permission::Rule(Bots, "ask_bots")).takes(&["botId", "jobId", "reason"], &["botId", "jobId"]),
        sees(BotGroupsList, Bots, Private, "List Bot groups", "List the groups in which the owner's Bots work together").takes(&["includeArchived"], &[]),
        mine(BotGroupCreate, "Create Bot group", "Put some of the owner's Bots in a group to work together").takes(&["name", "botIds", "requestId"], &["name", "botIds"]),
        mine(BotGroupUpdate, "Change Bot group", "Rename a group of Bots, or change who is in it").repeats().takes(&["groupId", "name", "botIds", "revision"], &["groupId"]),
        mine(BotGroupArchive, "Archive Bot group", "Put a group of Bots away, or bring it back with archived false").repeats().takes(&["groupId", "archived", "revision"], &["groupId"]),
    ]
};

/// A field an agent gives, and what the server calls it.
type Fields = &'static [(&'static str, &'static str)];

/// The request behind a step. `{field}` in the path is replaced with what the agent gave, always as one part of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub method: Method,
    pub path: &'static str,
    pub query: Fields,
    pub body: Fields,
    /// The server replaces everything here, unless it is told which parts are meant. It is told those that were given.
    pub in_parts: bool,
}

fn ask(method: Method, path: &'static str, query: Fields, body: Fields) -> Request {
    Request {
        method,
        path,
        query,
        body,
        in_parts: false,
    }
}
fn get(path: &'static str, query: Fields) -> Request {
    ask(Method::GET, path, query, &[])
}
fn post(path: &'static str, body: Fields) -> Request {
    ask(Method::POST, path, &[], body)
}
fn put(path: &'static str, body: Fields) -> Request {
    ask(Method::PUT, path, &[], body)
}
fn patch(path: &'static str, body: Fields) -> Request {
    ask(Method::PATCH, path, &[], body)
}
fn delete(path: &'static str) -> Request {
    ask(Method::DELETE, path, &[], &[])
}

const AUTOMOD: Fields = &[
    ("name", "name"),
    ("enabled", "enabled"),
    ("trigger", "trigger_kind"),
    ("keywords", "keywords"),
    ("mentionLimit", "mention_limit"),
    ("spamCount", "spam_count"),
    ("spamWindowSeconds", "spam_window_seconds"),
    ("checkProfiles", "check_profiles"),
    ("block", "action_block"),
    ("alertChannelId", "action_alert_conversation_id"),
    ("timeoutSeconds", "action_timeout_seconds"),
];
const VIEW: Fields = &[
    ("teamId", "team_id"),
    ("projectId", "project_id"),
    ("kind", "kind"),
    ("name", "name"),
    ("description", "description"),
    ("icon", "icon"),
    ("tone", "tone"),
    ("shared", "shared"),
    ("config", "config"),
    ("revision", "revision"),
];

/// What a step asks of the server. Most ask the same whatever they are given. The rest pick one of a few.
pub fn request(step: SpaceStep, args: &Value) -> Request {
    use SpaceStep as S;
    let text = |field: &str| args[field].as_str().unwrap_or_default().trim();
    let has = |field: &str| !text(field).is_empty();
    match step {
        S::Create => post("/spaces", &[("name", "name"), ("template", "template")]),
        S::Leave => post("/spaces/{spaceId}/leave", &[]),
        S::BansList => get("/spaces/{spaceId}/bans", &[]),
        S::InvitesList => get("/spaces/{spaceId}/invitations", &[]),
        S::InviteResend => post("/spaces/{spaceId}/invitations/{inviteId}/resend", &[]),
        S::InviteLinksList => get("/spaces/{spaceId}/invite-links", &[]),
        S::InviteLinkCreate => post(
            "/spaces/{spaceId}/invite-links",
            &[
                ("maxUses", "max_uses"),
                ("expiresInHours", "expires_in_hours"),
            ],
        ),
        S::InviteLinkDelete => delete("/spaces/{spaceId}/invite-links/{linkId}"),
        S::JoinRequestsList => get("/spaces/{spaceId}/join-requests", &[]),
        S::JoinRequestAnswer => post(
            "/spaces/{spaceId}/join-requests/{userId}",
            &[("approve", "approve")],
        ),
        S::PinsList if is_general(text("channelId")) => get("/spaces/{spaceId}/pins", &[]),
        S::PinsList => get("/spaces/{spaceId}/conversations/{channelId}/pins", &[]),
        S::ThreadsList if has("channelId") => get(
            "/spaces/{spaceId}/threads?scope=channel",
            &[
                ("channelId", "conversation_id"),
                ("includeClosed", "include_closed"),
                ("limit", "limit"),
            ],
        ),
        S::ThreadsList => get("/spaces/{spaceId}/threads", &[("limit", "limit")]),
        S::ThreadCreate => post(
            "/spaces/{spaceId}/threads",
            &[
                ("channelId", "conversation_id"),
                ("messageId", "root_message_id"),
                ("name", "name"),
                ("text", "content"),
                ("tagIds", "tag_ids"),
            ],
        ),
        S::ThreadUpdate => patch(
            "/spaces/{spaceId}/messages/{threadRootId}/thread",
            &[
                ("name", "name"),
                ("state", "state"),
                ("autoCloseHours", "auto_close_hours"),
            ],
        ),
        S::ThreadFollow => match text("op") {
            "mute" => put("/spaces/{spaceId}/messages/{threadRootId}/thread/mute", &[]),
            "unmute" => delete("/spaces/{spaceId}/messages/{threadRootId}/thread/mute"),
            "unfollow" => delete("/spaces/{spaceId}/messages/{threadRootId}/thread/follow"),
            _ => put(
                "/spaces/{spaceId}/messages/{threadRootId}/thread/follow",
                &[],
            ),
        },
        S::PostsList => get(
            "/spaces/{spaceId}/conversations/{channelId}/posts",
            &[
                ("sort", "sort"),
                ("tag", "tag"),
                ("query", "q"),
                ("includeClosed", "include_closed"),
                ("limit", "limit"),
            ],
        ),
        S::MessageForward => post(
            "/spaces/{spaceId}/messages/{messageId}/forward",
            &[("toChannelId", "target_conversation_id"), ("note", "note")],
        ),
        S::MessageUnread => post("/spaces/{spaceId}/messages/{messageId}/unread", &[]),
        S::MessagesAround => get(
            "/spaces/{spaceId}/messages/{messageId}/around",
            &[("limit", "each")],
        ),
        S::ReadAll => post(
            "/spaces/{spaceId}/read-all",
            &[("categoryId", "category_id")],
        ),
        S::PollCreate => post(
            "/spaces/{spaceId}/polls",
            &[
                ("channelId", "conversation_id"),
                ("threadRootId", "thread_root_id"),
                ("question", "question"),
                ("options", "options"),
                ("allowMultiple", "allow_multiple"),
                ("endsAt", "ends_at"),
            ],
        ),
        S::PollVote => put(
            "/spaces/{spaceId}/polls/{pollId}/vote",
            &[("optionIds", "option_ids")],
        ),
        S::PollClose => post("/spaces/{spaceId}/polls/{pollId}/close", &[]),
        S::PollDelete => delete("/spaces/{spaceId}/polls/{pollId}"),
        S::EventsList => get("/spaces/{spaceId}/events", &[]),
        S::EventCreate => post(
            "/spaces/{spaceId}/events",
            &[
                ("channelId", "conversation_id"),
                ("title", "title"),
                ("description", "description"),
                ("location", "location"),
                ("startsAt", "starts_at"),
                ("endsAt", "ends_at"),
            ],
        ),
        S::EventRsvp => put(
            "/spaces/{spaceId}/events/{eventId}/rsvp",
            &[("status", "status")],
        ),
        S::EventDelete => delete("/spaces/{spaceId}/events/{eventId}"),
        S::EmojiList => get("/spaces/{spaceId}/emoji", &[]),
        S::EmojiDelete => delete("/spaces/{spaceId}/emoji/{emojiId}"),
        S::StickersList => get("/spaces/{spaceId}/stickers", &[]),
        S::AuditLog => get(
            "/spaces/{spaceId}/audit-log",
            &[
                ("userId", "actor_user_id"),
                ("category", "category"),
                ("action", "action"),
                ("before", "before"),
                ("limit", "limit"),
            ],
        ),
        S::Analytics => get("/spaces/{spaceId}/analytics", &[]),
        S::AutomodList => get("/spaces/{spaceId}/automod-rules", &[]),
        S::AutomodSave if has("ruleId") => {
            patch("/spaces/{spaceId}/automod-rules/{ruleId}", AUTOMOD)
        }
        S::AutomodSave => post("/spaces/{spaceId}/automod-rules", AUTOMOD),
        S::AutomodDelete => delete("/spaces/{spaceId}/automod-rules/{ruleId}"),
        S::WelcomeGet => get("/spaces/{spaceId}/welcome", &[]),
        S::WelcomeSet => put(
            "/spaces/{spaceId}/welcome",
            &[("text", "welcome_message"), ("checklist", "checklist")],
        ),
        S::OnboardingGet => get("/spaces/{spaceId}/onboarding", &[]),
        S::OnboardingSet => put(
            "/spaces/{spaceId}/onboarding",
            &[("questions", "questions")],
        ),
        S::RoleDuplicate => post("/spaces/{spaceId}/roles/{roleId}/duplicate", &[]),
        S::RoleOrder => put("/spaces/{spaceId}/roles/order", &[("roleIds", "role_ids")]),
        S::ChannelDuplicate => post(
            "/spaces/{spaceId}/conversations/{channelId}/duplicate",
            &[("title", "title")],
        ),
        S::ChannelPlace => put(
            "/spaces/{spaceId}/conversations/{channelId}/place",
            &[("categoryId", "category_id"), ("afterId", "after_id")],
        ),
        S::ChannelJoin => post("/spaces/{spaceId}/conversations/{channelId}/join", &[]),
        S::ChannelLinksList => get(
            "/spaces/{spaceId}/channel-links",
            &[("channelId", "conversation_id")],
        ),
        S::ChannelLinkAdd => post(
            "/spaces/{spaceId}/channel-links",
            &[
                ("channelId", "conversation_id"),
                ("kind", "kind"),
                ("label", "label"),
                ("url", "url"),
                ("targetId", "target_id"),
            ],
        ),
        S::ChannelLinkDelete => delete("/spaces/{spaceId}/channel-links/{linkId}"),
        S::SharedMedia => get(
            "/spaces/{spaceId}/shared-media",
            &[
                ("channelId", "conversation_id"),
                ("kind", "kind"),
                ("query", "q"),
                ("userId", "from"),
                ("limit", "limit"),
                ("offset", "offset"),
            ],
        ),
        S::VoiceStatus => put(
            "/spaces/{spaceId}/conversations/{channelId}/voice-status",
            &[("text", "status")],
        ),

        S::StatusGet => get("/me/status", &[]),
        S::StatusSet => Request {
            in_parts: true,
            ..put(
                "/me/status",
                &[
                    ("status", "chosen"),
                    ("text", "custom_text"),
                    ("emoji", "custom_emoji"),
                    ("until", "custom_expires_at"),
                ],
            )
        },
        S::SavedList => get("/me/saved-messages", &[]),
        S::SavedAdd => put(
            "/me/saved-messages",
            &[
                ("spaceId", "space_id"),
                ("messageId", "message_id"),
                ("note", "note"),
            ],
        ),
        S::SavedRemove => delete("/me/saved-messages/{messageId}"),
        S::ScheduledList => get("/me/scheduled-messages", &[("spaceId", "space_id")]),
        S::ScheduledCreate => post(
            "/me/scheduled-messages",
            &[
                ("spaceId", "space_id"),
                ("channelId", "conversation_id"),
                ("text", "content"),
                ("sendAt", "send_at"),
                ("threadRootId", "thread_root_id"),
                ("replyToMessageId", "reply_to_message_id"),
                ("silent", "silent"),
            ],
        ),
        S::ScheduledUpdate => patch(
            "/me/scheduled-messages/{scheduledId}",
            &[("text", "content"), ("sendAt", "send_at")],
        ),
        S::ScheduledDelete => delete("/me/scheduled-messages/{scheduledId}"),
        S::ScheduledSendNow => post("/me/scheduled-messages/{scheduledId}/send-now", &[]),
        S::RemindersList => get("/me/reminders", &[]),
        S::ReminderAdd => post(
            "/me/reminders",
            &[
                ("spaceId", "space_id"),
                ("messageId", "message_id"),
                ("note", "note"),
                ("remindAt", "remind_at"),
            ],
        ),
        S::ReminderDelete => delete("/me/reminders/{reminderId}"),
        S::UnreadList => get("/me/unread-channels", &[]),
        S::WaitingList => get("/me/waiting", &[]),
        S::NotificationsGet => get("/me/notification-prefs", &[]),
        // What is said of one place is put together from several fields, by whoever sends this.
        S::NotificationsSet => Request {
            in_parts: true,
            ..put(
                "/me/notification-prefs",
                &[
                    ("defaultLevel", "default_level"),
                    ("quietHours", "quiet_hours_enabled"),
                    ("quietFrom", "quiet_hours_start"),
                    ("quietTo", "quiet_hours_end"),
                    ("timezone", "quiet_hours_tz"),
                ],
            )
        },
        S::Search => get(
            "/search",
            &[("query", "q"), ("spaceId", "space_id"), ("limit", "limit")],
        ),

        S::MemberAdd => post(
            "/spaces/{spaceId}/teams/{teamId}/members",
            &[("userId", "user_id"), ("role", "role")],
        ),
        S::MemberSet => patch(
            "/spaces/{spaceId}/teams/{teamId}/members/{userId}",
            &[("role", "role")],
        ),
        S::MemberRemove => delete("/spaces/{spaceId}/teams/{teamId}/members/{userId}"),
        S::CycleUpdate => patch(
            "/spaces/{spaceId}/team-cycles/{cycleId}",
            &[
                ("name", "name"),
                ("description", "description"),
                ("endsOn", "ends_on"),
            ],
        ),
        S::CycleDays => get("/spaces/{spaceId}/team-cycles/{cycleId}/days", &[]),
        S::ProjectUpdateEdit => patch(
            "/spaces/{spaceId}/project-updates/{updateId}",
            &[("health", "health"), ("body", "body")],
        ),
        S::ProjectUpdateDelete => delete("/spaces/{spaceId}/project-updates/{updateId}"),
        S::CommentReact => put(
            "/spaces/{spaceId}/task-comments/{commentId}/reactions",
            &[("emoji", "emoji"), ("on", "on")],
        ),
        S::FavoritesList => get("/spaces/{spaceId}/task-favorites", &[]),
        S::FavoritesSet => put(
            "/spaces/{spaceId}/task-favorites",
            &[("favorites", "favorites")],
        ),
        S::InboxList => get("/spaces/{spaceId}/task-inbox", &[]),
        S::InboxRead if has("itemId") => patch(
            "/spaces/{spaceId}/task-inbox/{itemId}",
            &[("read", "read"), ("snoozedUntil", "snoozed_until")],
        ),
        S::InboxRead => post("/spaces/{spaceId}/task-inbox/read", &[]),
        S::InboxArchive if !has("itemId") && args["all"] == true => {
            delete("/spaces/{spaceId}/task-inbox?scope=all")
        }
        S::InboxArchive => delete("/spaces/{spaceId}/task-inbox/{itemId}"),
        S::InboxRestore => post(
            "/spaces/{spaceId}/task-inbox/restore",
            &[("itemIds", "ids")],
        ),
        S::LabelMerge => post(
            "/spaces/{spaceId}/task-labels/{labelId}/merge",
            &[("intoLabelId", "into")],
        ),
        S::ResourcesList => get("/spaces/{spaceId}/task-resources", &[]),
        S::ResourceAdd => post(
            "/spaces/{spaceId}/task-resources",
            &[
                ("teamId", "team_id"),
                ("projectId", "project_id"),
                ("url", "url"),
                ("title", "title"),
            ],
        ),
        S::ResourceDelete => delete("/spaces/{spaceId}/task-resources/{resourceId}"),
        S::ViewsList => get("/spaces/{spaceId}/task-views", &[]),
        S::ViewSave if has("viewId") => patch("/spaces/{spaceId}/task-views/{viewId}", VIEW),
        S::ViewSave => post("/spaces/{spaceId}/task-views", VIEW),
        S::ViewDelete => delete("/spaces/{spaceId}/task-views/{viewId}"),
        S::TaskSubscribe => put(
            "/spaces/{spaceId}/tasks/{taskId}/subscription",
            &[("userId", "user_id"), ("subscribed", "subscribed")],
        ),
        S::TaskRemind => put(
            "/spaces/{spaceId}/tasks/{taskId}/reminder",
            &[("until", "until")],
        ),
        S::TaskHistory => get("/spaces/{spaceId}/tasks/{taskId}/descriptions", &[]),

        S::CommentsAdd => post(
            "/spaces/{spaceId}/artifacts/{artifactId}/comments",
            &[
                ("body", "body"),
                ("anchor", "anchor"),
                ("mentions", "mentions"),
            ],
        ),

        S::CalendarSettingsGet => get("/me/calendar/settings", &[]),
        S::CalendarSettings => put(
            "/me/calendar/settings",
            &[
                ("timezone", "timezone"),
                ("usableHours", "usable_hours"),
                ("maxSessionMinutes", "max_session_minutes"),
                ("reminderMinutes", "reminder_minutes_before"),
            ],
        ),

        S::BotJobStop => post(
            "/me/bots/{botId}/jobs/{jobId}/stop",
            &[("reason", "reason")],
        ),
        S::BotGroupsList => get("/me/bot-groups", &[("includeArchived", "include_archived")]),
        S::BotGroupCreate => post("/me/bot-groups", &[("name", "name"), ("botIds", "bot_ids")]),
        S::BotGroupUpdate => patch(
            "/me/bot-groups/{groupId}",
            &[
                ("name", "name"),
                ("botIds", "bot_ids"),
                ("revision", "expected_revision"),
            ],
        ),
        S::BotGroupArchive => post(
            "/me/bot-groups/{groupId}/archive",
            &[("archived", "archived"), ("revision", "expected_revision")],
        ),
    }
}

/// Whether a channel is the Space's general chat, which has no ID of its own.
pub fn is_general(channel: &str) -> bool {
    channel.is_empty() || channel.eq_ignore_ascii_case("general")
}

const TIME: &str = "A time such as 2026-03-09T14:00:00Z";

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn one_of(values: &[&str]) -> Value {
    json!({ "type": "string", "enum": values })
}

fn number(least: i64, most: i64, about: &str) -> Value {
    json!({ "type": "integer", "minimum": least, "maximum": most, "description": about })
}

fn switch(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn strings(about: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": about })
}

fn objects(about: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "array",
        "description": about,
        "items": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        },
    })
}

pub(super) fn field(step: SpaceStep, field: &str) -> Option<Value> {
    use SpaceStep as S;
    Some(match (step, field) {
        (S::Create, "template") => json!({
            "type": "string", "enum": ["engineering", "product", "design", "small_team"],
            "description": "Channels and roles to start with. Left out, it is empty",
        }),
        (S::InviteResend, "inviteId") => text("From spaces_invites_list"),
        (S::InviteLinkDelete, "linkId") => text("From spaces_invite_links_list"),
        (S::InviteLinkCreate, "maxUses") => number(0, 10_000, "0 is as many as come"),
        (S::InviteLinkCreate, "expiresInHours") => number(0, 8760, "0 is never"),
        (S::JoinRequestAnswer, "userId") => text("From spaces_join_requests_list"),
        (S::JoinRequestAnswer, "approve") => switch("false turns them down"),
        (_, "includeClosed") => switch("Closed ones too"),
        (S::ThreadCreate, "messageId") => {
            text("The message the thread is about. Left out, text is its first message")
        }
        (S::ThreadCreate, "name") => text("A few words everyone sees"),
        (S::ThreadCreate, "tagIds") => strings("Of a forum's tags, as spaces_posts_list shows them"),
        (S::ThreadUpdate, "state") => one_of(&["open", "closed", "locked"]),
        (S::ThreadUpdate, "autoCloseHours") => {
            number(0, 8760, "Hours without a reply after which it closes. 0 is never")
        }
        (S::ThreadFollow, "op") => one_of(&["follow", "unfollow", "mute", "unmute"]),
        (S::PostsList, "sort") => one_of(&["activity", "newest", "replies"]),
        (S::PostsList, "tag") => text("The ID of a tag"),
        (S::MessageForward, "toChannelId") => {
            text("Where it goes, from spaces_channels_list, or \"general\"")
        }
        (S::MessageForward, "note") => text("The owner's words above it"),
        (S::MessagesAround, "limit") => number(1, 20, "How many on each side"),
        (S::PollCreate, "options") => json!({
            "type": "array", "items": { "type": "string" }, "minItems": 2,
            "description": "What people choose from",
        }),
        (S::PollCreate, "allowMultiple") => switch("Whether someone may choose several"),
        (S::PollCreate, "endsAt") => text("When voting ends, such as 2026-03-09T14:00:00Z"),
        (S::PollVote | S::PollClose | S::PollDelete, "pollId") => {
            text("The id of the `poll` of a message")
        }
        (S::PollVote, "optionIds") => strings("Every option the owner votes for. Empty takes the vote back"),
        (S::EventRsvp | S::EventDelete, "eventId") => text("From spaces_events_list"),
        (S::EventRsvp, "status") => one_of(&["going", "maybe", "declined"]),
        (S::EventCreate, "startsAt" | "endsAt") => text(TIME),
        (S::EmojiDelete, "emojiId") => text("From spaces_emoji_list"),
        (S::AuditLog, "userId") => text("Only what this person did"),
        (S::AuditLog, "category" | "action") => text("Only entries with this one, as the entries name it"),
        (S::AuditLog, "before") => json!({
            "type": "integer", "description": "The id of the oldest entry you have, for older ones",
        }),
        (S::AuditLog | S::SharedMedia, "limit") => number(1, 100, "How many at most"),
        (S::AutomodSave | S::AutomodDelete, "ruleId") => text("From spaces_automod_list"),
        (S::AutomodSave, "trigger") => one_of(&["blocked_words", "mention_limit", "spam_burst"]),
        (S::AutomodSave, "keywords") => strings("For blocked_words"),
        (S::AutomodSave, "mentionLimit") => number(1, 50, "For mention_limit: how many a message may have"),
        (S::AutomodSave, "spamCount") => number(2, 30, "For spam_burst: how many messages are too many"),
        (S::AutomodSave, "spamWindowSeconds") => number(3, 120, "For spam_burst: within how long"),
        (S::AutomodSave, "checkProfiles") => switch("Whether names and statuses are checked too"),
        (S::AutomodSave, "block") => switch("Whether the message is stopped"),
        (S::AutomodSave, "alertChannelId") => {
            text("The channel that is told, from spaces_channels_list. It can't be general")
        }
        (S::AutomodSave, "timeoutSeconds") => {
            number(0, 604_800, "How long the writer can't write. 0 is not at all")
        }
        (S::WelcomeSet, "text") => text("The whole welcome message"),
        (S::WelcomeSet, "checklist") => objects(
            "Every step there is afterwards, at most 10",
            json!({
                "id": text("Of a step that is there. Left out, it is a new one"),
                "title": { "type": "string" },
                "channel_id": text("A channel the step opens"),
            }),
            &["title"],
        ),
        (S::OnboardingSet, "questions") => objects(
            "Every question there is afterwards, at most 12",
            json!({
                "id": text("Of a question that is there. Left out, it is a new one"),
                "question": { "type": "string" },
                "multiple": switch("Whether someone may choose several"),
                "required": { "type": "boolean" },
                "position": { "type": "integer" },
                "options": objects(
                    "At most 12",
                    json!({
                        "id": text("Of an option that is there. Left out, it is a new one"),
                        "label": { "type": "string" },
                        "emoji": { "type": "string" },
                        "channel_ids": strings("The channels it joins"),
                        "role_ids": strings("The roles it gives. None that gives rights over others"),
                    }),
                    &["label"],
                ),
            }),
            &["question", "options"],
        ),
        (S::RoleOrder, "roleIds") => strings("Every role of the Space, from spaces_roles_list"),
        (S::ChannelDuplicate, "title") => text("The name of the new one"),
        (S::ChannelPlace, "categoryId") => {
            text("From spaces_channels_list. Left out, it goes to the first category")
        }
        (S::ChannelPlace, "afterId") => text("The channel it comes after. Left out, it comes first"),
        (S::ChannelLinkAdd, "kind") => one_of(&["url", "artifact", "file", "task"]),
        (S::ChannelLinkAdd, "url") => text("For a url"),
        (S::ChannelLinkAdd, "targetId") => text("The artifactId or taskId of anything else"),
        (S::ChannelLinkDelete, "linkId") => text("From spaces_channel_links_list"),
        (S::SharedMedia, "kind") => one_of(&["all", "files", "links"]),
        (S::SharedMedia, "userId") => text("Only what this person sent"),
        (S::VoiceStatus, "text") => text("A few words. \"\" takes them away"),

        (S::StatusSet, "status") => one_of(&["online", "idle", "dnd", "invisible"]),
        (S::StatusSet, "text") => text("A few words. \"\" takes them away"),
        (S::StatusSet, "emoji") => text("One emoji beside the words"),
        (S::StatusSet, "until") => text("When the words and the emoji go away, such as 2026-03-09T14:00:00Z. \"\" is never"),
        (S::SavedAdd | S::ReminderAdd, "note") => text("A few words the owner sees beside it"),
        (S::ScheduledList, "spaceId") => text("Only those of this Space"),
        (S::ScheduledCreate | S::ScheduledUpdate, "sendAt") | (S::ReminderAdd, "remindAt") => text(TIME),
        (S::ScheduledCreate, "silent") => switch("Whether it notifies nobody"),
        (_, "scheduledId") => text("From me_scheduled_list"),
        (S::ReminderDelete, "reminderId") => text("From me_reminders_list"),
        (S::NotificationsSet, "level" | "defaultLevel") => one_of(&["all", "mentions", "off"]),
        (S::NotificationsSet, "muted") => switch("Mutes the place until the owner says otherwise"),
        (S::NotificationsSet, "mutedUntil") => text("Mutes the place until then, such as 2026-03-09T14:00:00Z"),
        (S::NotificationsSet, "quietHours") => switch("Whether the quiet hours are on"),
        (S::NotificationsSet, "quietFrom" | "quietTo") => text("An hour such as 22:00"),
        (S::Search, "spaceId") => text("Only this Space"),

        (S::MemberAdd | S::MemberSet, "role") => one_of(&["member", "admin"]),
        (S::CycleUpdate, "endsOn") => text("A day such as 2026-03-09"),
        (S::ProjectUpdateEdit, "health") => one_of(&["on_track", "at_risk", "off_track"]),
        (S::ProjectUpdateEdit | S::ProjectUpdateDelete, "updateId") => text("From teams_project_get"),
        (S::CommentReact, "commentId") => text("From teams_task_get"),
        (S::CommentReact, "on") => switch("false takes the reaction back"),
        (S::FavoritesSet, "favorites") => objects(
            "Every favorite there is afterwards, in order",
            json!({
                "kind": one_of(&["task", "project", "view", "team", "cycle", "label"]),
                "target_id": text("The id of that thing"),
            }),
            &["kind", "target_id"],
        ),
        (S::InboxRead | S::InboxArchive, "itemId") => text("From teams_inbox_list"),
        (S::InboxRestore, "itemIds") => strings("The ids they had in teams_inbox_list"),
        (S::InboxRead, "read") => switch("false makes the one of itemId unread again"),
        (S::InboxRead, "snoozedUntil") => {
            text("Hides the one of itemId until then, such as 2026-03-09T14:00:00Z. A time that is over brings it back")
        }
        (S::LabelMerge, "labelId") => text("The label that goes away, from teams_setup_get"),
        (S::LabelMerge, "intoLabelId") => text("The label that stays, from teams_setup_get"),
        (S::ResourceAdd, "projectId") => text("Instead of a team. From teams_project_list"),
        (S::ResourceDelete, "resourceId") => text("From teams_resources_list"),
        (S::ViewSave | S::ViewDelete, "viewId") => text("From teams_views_list"),
        (S::ViewSave, "kind") => one_of(&["tasks", "projects"]),
        (S::ViewSave, "name") => text("A new view needs one"),
        (S::ViewSave, "shared") => switch("Whether everyone who sees its team or project has it"),
        (S::ViewSave, "projectId") => text("Instead of a team. From teams_project_list"),
        (S::ViewSave, "config") => json!({
            "type": "object", "description": "Filters, grouping and order, as teams_views_list shows them",
        }),
        (S::ViewSave, "tone") => number(0, 7, "Its color"),
        (S::TaskSubscribe, "userId") => text("A teammate, from spaces_members_list. Left out, it is the owner"),
        (S::TaskSubscribe, "subscribed") => switch("false stops it"),
        (S::TaskRemind, "until") => text(TIME),

        (S::CommentsAdd, "anchor") => json!({
            "type": "object",
            "description": "What it is about, as library_comments_list shows it for others. Left out, it is about the whole file",
        }),
        (S::CommentsAdd, "mentions") => strings("The userId of everyone who is told"),

        (S::CalendarSettings, "usableHours") => objects(
            "When work may be planned. A day without any is free",
            json!({
                "day": number(0, 6, "0 is Sunday and 6 is Saturday"),
                "start": text("Such as 09:00"),
                "end": text("Such as 17:30"),
            }),
            &["day", "start", "end"],
        ),
        (S::CalendarSettings, "maxSessionMinutes") => number(15, 480, "The longest work session"),
        (S::CalendarSettings, "reminderMinutes") => {
            number(0, 1440, "How long before something the owner is reminded. 0 is never")
        }

        (S::BotJobStop, "jobId") => text("From bots_job_history"),
        (S::BotGroupCreate | S::BotGroupUpdate, "botIds") => {
            strings("Every Bot in it afterwards, from bots_list")
        }
        (S::BotGroupUpdate | S::BotGroupArchive, "groupId") => text("From bots_groups_list"),
        (S::BotGroupArchive, "archived") => switch("Left out, it is put away"),
        _ => return None,
    })
}
