import {
  fileValue,
  filesOf,
  names,
  part,
  said,
  toBase64,
  utf8,
  type Direct,
  type Params,
  type Sender,
} from "./send.ts";

type Json = Record<string, unknown>;
const graph = "https://graph.microsoft.com/v1.0";
const token = (params: Params) => said(params, "accessToken");

const people = (value: unknown) => names(value).map((address) => ({ emailAddress: { address } }));

function written(params: Params): Json {
  const files = filesOf(params.attachments);
  const to = people(params.to);
  if (!to.length) throw new Error("Say who the email is for.");
  return {
    subject: said(params, "subject"),
    body: {
      contentType: params.contentType === "html" ? "HTML" : "Text",
      content: said(params, "body"),
    },
    toRecipients: to,
    ccRecipients: people(params.cc),
    bccRecipients: people(params.bcc),
    ...(params.replyTo ? { replyTo: people(params.replyTo) } : {}),
    ...(params.importance ? { importance: said(params, "importance") } : {}),
    ...(files.length
      ? {
          attachments: files.map(({ name, mimeType, bytes }) => ({
            "@odata.type": "#microsoft.graph.fileAttachment",
            name,
            contentType: mimeType,
            contentBytes: toBase64(bytes),
          })),
        }
      : {}),
  };
}

const email = (params: Params) => `${graph}/me/messages/${part(params, "messageId")}`;

const marked =
  (isRead: boolean): Direct =>
  async (params, send) => {
    await send.json(email(params), { method: "PATCH", token: token(params), json: { isRead } });
    return {
      success: true,
      message: isRead ? "Marked as read" : "Marked as unread",
      messageId: said(params, "messageId"),
      isRead,
    };
  };

const relocated =
  (how: "move" | "copy"): Direct =>
  async (params, send) => {
    const destinationId = said(params, "destinationId");
    const made = await send.json<{ id: string; parentFolderId?: string }>(
      `${email(params)}/${how}`,
      {
        token: token(params),
        json: { destinationId },
      },
    );
    return how === "move"
      ? {
          success: true,
          message: "Email moved",
          messageId: made.id,
          newFolderId: made.parentFolderId ?? destinationId,
        }
      : {
          success: true,
          message: "Email copied",
          originalMessageId: said(params, "messageId"),
          copiedMessageId: made.id,
          destinationFolderId: made.parentFolderId ?? destinationId,
        };
  };

const post =
  (url: (params: Params) => string, about: (params: Params) => Json): Direct =>
  async (params, send) => {
    if (filesOf(params.files).length)
      throw new Error(
        "Misty can't attach files to a Teams message yet. Share a link to the file instead.",
      );
    const contentType = params.contentType === "html" ? "html" : "text";
    const made = await send.json<{
      id: string;
      createdDateTime?: string;
      webUrl?: string;
      body?: { content?: string };
    }>(url(params), {
      token: token(params),
      json: { body: { contentType, content: said(params, "content") } },
    });
    return {
      success: true,
      messageId: made.id,
      ...about(params),
      createdTime: made.createdDateTime,
      url: made.webUrl ?? "",
      updatedContent: false,
      content: made.body?.content ?? said(params, "content"),
      attachmentCount: 0,
      files: [],
    };
  };

const member = (id: string) => ({
  "@odata.type": "#microsoft.graph.aadUserConversationMember",
  roles: ["owner"],
  "user@odata.bind": `${graph}/users('${encodeURIComponent(id.replaceAll("'", "''"))}')`,
});

const me = async (params: Params, send: Sender) =>
  (await send.json<{ id: string }>(`${graph}/me?$select=id`, { token: token(params) })).id;

const home = (params: Params) =>
  params.driveId ? `${graph}/drives/${part(params, "driveId")}` : `${graph}/me/drive`;

export const microsoftActions: Record<string, Direct> = {
  async outlook_send(params, send) {
    const message = written(params);
    const answered = said(params, "replyToMessageId");
    await send.raw(
      answered
        ? `${graph}/me/messages/${encodeURIComponent(answered)}/reply`
        : `${graph}/me/sendMail`,
      { token: token(params), json: answered ? { message } : { message, saveToSentItems: true } },
    );
    return {
      success: true,
      status: "sent",
      timestamp: new Date().toISOString(),
      message: "Email sent",
    };
  },
  async outlook_draft(params, send) {
    const made = await send.json<{ id: string; subject?: string }>(`${graph}/me/messages`, {
      token: token(params),
      json: written(params),
    });
    return {
      success: true,
      messageId: made.id,
      status: "drafted",
      subject: made.subject,
      timestamp: new Date().toISOString(),
      message: "Draft made",
    };
  },
  outlook_move: relocated("move"),
  outlook_copy: relocated("copy"),
  outlook_mark_read: marked(true),
  outlook_mark_unread: marked(false),
  async outlook_delete(params, send) {
    // It goes to Deleted Items, where the person can still get it back.
    await send.raw(email(params), { method: "DELETE", token: token(params) });
    return {
      success: true,
      message: "Email deleted",
      messageId: said(params, "messageId"),
      status: "deleted",
    };
  },
  async outlook_get_attachment(params, send) {
    const got = await send.json<
      Json & { name: string; contentType?: string; contentBytes?: string; size?: number }
    >(`${email(params)}/attachments/${part(params, "attachmentId")}`, { token: token(params) });
    const { contentBytes, ...about } = got;
    return {
      message: `Read ${got.name}`,
      results: { ...about, attachmentType: got["@odata.type"] },
      attachments: contentBytes
        ? [{ name: got.name, mimeType: got.contentType, data: contentBytes, size: got.size }]
        : [],
    };
  },
  microsoft_teams_write_chat: post(
    (params) => `${graph}/chats/${part(params, "chatId")}/messages`,
    (params) => ({ chatId: said(params, "chatId") }),
  ),
  microsoft_teams_write_channel: post(
    (params) =>
      `${graph}/teams/${part(params, "teamId")}/channels/${part(params, "channelId")}/messages`,
    (params) => ({ teamId: said(params, "teamId"), channelId: said(params, "channelId") }),
  ),
  async microsoft_teams_delete_chat_message(params, send) {
    await send.raw(
      `${graph}/users/${await me(params, send)}/chats/${part(params, "chatId")}/messages/${part(params, "messageId")}/softDelete`,
      { method: "POST", token: token(params) },
    );
    return { success: true, deleted: true, messageId: said(params, "messageId") };
  },
  async microsoft_teams_create_chat(params, send) {
    const own = await me(params, send);
    const members = [own, ...names(params.members).filter((id) => id !== own)].map(member);
    const chatType = params.chatType === "group" ? "group" : "oneOnOne";
    const topic = chatType === "group" ? said(params, "topic") : "";
    const made = await send.json<Json>(`${graph}/chats`, {
      token: token(params),
      json: { chatType, members, ...(topic ? { topic } : {}) },
    });
    return {
      chatId: made.id,
      chatType: made.chatType,
      topic: made.topic ?? null,
      webUrl: made.webUrl ?? null,
      createdTime: made.createdDateTime,
    };
  },
  async microsoft_teams_create_channel(params, send) {
    const membershipType = said(params, "membershipType") || "standard";
    const made = await send.json<Json>(`${graph}/teams/${part(params, "teamId")}/channels`, {
      token: token(params),
      json: {
        displayName: said(params, "displayName"),
        description: said(params, "description"),
        membershipType,
        ...(membershipType === "standard" ? {} : { members: [member(await me(params, send))] }),
      },
    });
    return {
      teamId: said(params, "teamId"),
      channelId: made.id,
      displayName: made.displayName,
      description: made.description ?? null,
      membershipType: made.membershipType ?? membershipType,
      webUrl: made.webUrl ?? null,
    };
  },
  async onedrive_upload(params, send) {
    const [file] = filesOf(params.file);
    const folder = params.folderId ? `items/${part(params, "folderId")}` : "root";
    const rule = said(params, "conflictBehavior") || "rename";
    const made = await send.json(
      `${home(params)}/${folder}:/${part(params, "fileName")}:/content?@microsoft.graph.conflictBehavior=${encodeURIComponent(rule)}`,
      {
        method: "PUT",
        token: token(params),
        bytes: file?.bytes ?? utf8(said(params, "content")),
        headers: { "Content-Type": file?.mimeType ?? (said(params, "mimeType") || "text/plain") },
      },
    );
    return { success: true, file: made };
  },
  async onedrive_download(params, send) {
    const item = await send.json<Json & { name: string; file?: { mimeType?: string } }>(
      `${home(params)}/items/${part(params, "fileId")}`,
      { token: token(params) },
    );
    const url = item["@microsoft.graph.downloadUrl"];
    if (typeof url !== "string") throw new Error("That isn't a file, so it can't be downloaded.");
    const { bytes } = await send.raw(url);
    const type = item.file?.mimeType ?? "application/octet-stream";
    return { file: fileValue(said(params, "fileName") || item.name, type, bytes) };
  },
  async onedrive_copy(params, send) {
    const name = said(params, "destinationFileName");
    const answer = await send.raw(`${home(params)}/items/${part(params, "fileId")}/copy`, {
      token: token(params),
      json: {
        parentReference: {
          id: said(params, "destinationFolderId"),
          ...(params.destinationDriveId ? { driveId: said(params, "destinationDriveId") } : {}),
        },
        ...(name ? { name } : {}),
      },
    });
    return {
      success: true,
      sourceFileId: said(params, "fileId"),
      name: name || null,
      monitorUrl: answer.headers.location ?? null,
    };
  },
};
