import {
  fileValue,
  filesOf,
  said,
  type Direct,
  type FileValue,
  type Params,
  type Sender,
} from "./send.ts";

type Json = Record<string, unknown>;
type Message = Json & { ts?: string; thread_ts?: string };

const tokenOf = (params: Params) => {
  const token = said(params, params.authMethod === "bot_token" ? "botToken" : "accessToken");
  const found = token || said(params, "accessToken") || said(params, "botToken");
  if (!found) throw new Error("Choose a Slack account first.");
  return found;
};

const words: Record<string, string> = {
  not_in_channel: "The Slack app isn't in that channel. Invite it there first.",
  channel_not_found: "Slack doesn't know that channel, or the app can't see it.",
  missing_scope:
    "The Slack token isn't allowed to do that. Give the app that permission and add it again.",
  invalid_auth: "Slack didn't accept the token.",
  token_expired: "The Slack token has expired.",
};

async function slack<T = Json>(
  send: Sender,
  params: Params,
  method: string,
  form: Json,
): Promise<T> {
  const answer = await send.json<Json>(`https://slack.com/api/${method}`, {
    token: tokenOf(params),
    form,
  });
  if (answer.ok !== true) {
    const error = String(answer.error ?? "unknown");
    throw new Error(words[error] ?? `Slack said ${error.replaceAll("_", " ")}.`);
  }
  return answer as T;
}

async function place(send: Sender, params: Params): Promise<string> {
  const person = said(params, "dmUserId").trim();
  if (params.destinationType === "dm" || (person && !said(params, "channel"))) {
    if (!person) throw new Error("Say who the message is for.");
    const { channel } = await slack<{ channel: { id: string } }>(
      send,
      params,
      "conversations.open",
      {
        users: person,
      },
    );
    return channel.id;
  }
  const channel = said(params, "channel").trim();
  if (!channel) throw new Error("Choose a channel first.");
  return channel;
}

async function share(send: Sender, params: Params, channel: string, files: FileValue[]) {
  const shared: { id: string; title: string }[] = [];
  for (const file of files) {
    const { upload_url, file_id } = await slack<{ upload_url: string; file_id: string }>(
      send,
      params,
      "files.getUploadURLExternal",
      { filename: file.name, length: file.bytes.length },
    );
    await send.raw(upload_url, { bytes: file.bytes, headers: { "Content-Type": file.mimeType } });
    shared.push({ id: file_id, title: file.name });
  }
  await slack(send, params, "files.completeUploadExternal", {
    files: shared,
    channel_id: channel,
    initial_comment: said(params, "text"),
    thread_ts: said(params, "threadTs"),
  });
}

async function pages(send: Sender, params: Params, method: string, form: Json) {
  const messages: Message[] = [];
  const most = Math.min(Math.max(Number(params.maxPages) || 1, 1), 20);
  let cursor = said(params, "cursor");
  let read = 0;
  let more = false;
  do {
    const answer = await slack<{
      messages?: Message[];
      has_more?: boolean;
      response_metadata?: { next_cursor?: string };
    }>(send, params, method, {
      ...form,
      oldest: said(params, "oldest"),
      latest: said(params, "latest"),
      inclusive: params.inclusive,
      limit: Math.min(Number(params.limit) || 100, 200),
      cursor,
    });
    messages.push(...(answer.messages ?? []));
    cursor = answer.response_metadata?.next_cursor ?? "";
    more = Boolean(answer.has_more ?? cursor);
    read += 1;
  } while (cursor && read < most);
  return { messages, hasMore: more, nextCursor: cursor || null, pages: read };
}

const message: Direct = async (params, send) => {
  const channel = await place(send, params);
  const files = filesOf(params.files);
  if (files.length) {
    await share(send, params, channel, files);
    return {
      message: { text: said(params, "text") },
      ts: null,
      channel,
      fileCount: files.length,
      files: [],
    };
  }
  const answer = await slack<{ ts: string; channel: string; message: Message }>(
    send,
    params,
    "chat.postMessage",
    {
      channel,
      text: said(params, "text"),
      thread_ts: said(params, "threadTs"),
      blocks: params.blocks,
    },
  );
  return {
    message: answer.message,
    ts: answer.ts,
    channel: answer.channel,
    fileCount: 0,
    files: [],
  };
};

const react =
  (method: string, content: string): Direct =>
  async (params, send) => {
    const at = { channel: said(params, "channel"), timestamp: said(params, "timestamp") };
    const name = said(params, "name").replaceAll(":", "").trim();
    await slack(send, params, method, { ...at, name });
    return { content, metadata: { ...at, reaction: name } };
  };

export const slackActions: Record<string, Direct> = {
  slack_message: message,
  async slack_ephemeral_message(params, send) {
    const channel = said(params, "channel");
    const answer = await slack<{ message_ts: string }>(send, params, "chat.postEphemeral", {
      channel,
      user: said(params, "user"),
      text: said(params, "text"),
      thread_ts: said(params, "threadTs"),
      blocks: params.blocks,
    });
    return { messageTs: answer.message_ts, channel };
  },
  async slack_message_reader(params, send) {
    const channel = await place(send, params);
    const answer = await slack<{ messages?: Message[] }>(send, params, "conversations.history", {
      channel,
      limit: Math.min(Math.max(Number(params.limit) || 10, 1), 100),
      oldest: said(params, "oldest"),
      latest: said(params, "latest"),
    });
    return { messages: answer.messages ?? [] };
  },
  async slack_get_channel_history(params, send) {
    const { messages, ...rest } = await pages(send, params, "conversations.history", {
      channel: said(params, "channel"),
    });
    return { messages, count: messages.length, ...rest };
  },
  async slack_get_thread_replies(params, send) {
    const { messages, ...rest } = await pages(send, params, "conversations.replies", {
      channel: said(params, "channel"),
      ts: said(params, "threadTs"),
    });
    const parent = messages.find((each) => each.ts === each.thread_ts) ?? null;
    const replies = messages.filter((each) => each !== parent);
    return { parentMessage: parent, replies, messages, replyCount: replies.length, ...rest };
  },
  async slack_list_channels(params, send) {
    const answer = await slack<{
      channels?: (Json & { id: string; name: string })[];
      response_metadata?: { next_cursor?: string };
    }>(send, params, "conversations.list", {
      types: params.includePrivate === false ? "public_channel" : "public_channel,private_channel",
      exclude_archived: params.excludeArchived !== false,
      limit: Math.min(Number(params.limit) || 100, 200),
      cursor: said(params, "cursor"),
    });
    const channels = answer.channels ?? [];
    const next = answer.response_metadata?.next_cursor || null;
    return {
      channels,
      ids: channels.map(({ id }) => id),
      names: channels.map(({ name }) => name),
      count: channels.length,
      hasMore: Boolean(next),
      nextCursor: next,
    };
  },
  async slack_download(params, send) {
    const { file } = await slack<{
      file: {
        name?: string;
        mimetype?: string;
        url_private_download?: string;
        url_private?: string;
      };
    }>(send, params, "files.info", { file: said(params, "fileId") });
    const url = file.url_private_download ?? file.url_private ?? "";
    // The token goes to Slack only.
    if (!/^https:\/\/files\.slack\.com\//.test(url))
      throw new Error("Slack has no download for that file.");
    const { bytes } = await send.raw(url, { token: tokenOf(params) });
    const name = said(params, "fileName") || file.name || "file";
    return { file: fileValue(name, file.mimetype ?? "application/octet-stream", bytes) };
  },
  async slack_update_message(params, send) {
    const answer = await slack<{ ts: string; channel: string; text: string; message?: Message }>(
      send,
      params,
      "chat.update",
      {
        channel: said(params, "channel"),
        ts: said(params, "timestamp"),
        text: said(params, "text"),
        blocks: params.blocks,
      },
    );
    return {
      message: { ...answer.message, ts: answer.ts },
      content: "Message updated",
      metadata: { channel: answer.channel, timestamp: answer.ts, text: answer.text },
    };
  },
  async slack_delete_message(params, send) {
    const at = { channel: said(params, "channel"), timestamp: said(params, "timestamp") };
    await slack(send, params, "chat.delete", { channel: at.channel, ts: at.timestamp });
    return { content: "Message deleted", metadata: at };
  },
  slack_add_reaction: react("reactions.add", "Reaction added"),
  slack_remove_reaction: react("reactions.remove", "Reaction removed"),
};
