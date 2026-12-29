import {
  filesOf,
  names,
  part,
  said,
  toBase64,
  utf8,
  withFiles,
  type Direct,
  type Params,
} from "./send.ts";

type Json = Record<string, unknown>;

const asJson = (value: unknown): unknown => {
  if (typeof value !== "string" || !value.trim()) return value || undefined;
  return JSON.parse(value) as unknown;
};

const github = (params: Params) => ({
  token: said(params, "apiKey"),
  headers: { Accept: "application/vnd.github+json", "X-GitHub-Api-Version": "2022-11-28" },
});
const repository = (params: Params) =>
  `https://api.github.com/repos/${part(params, "owner")}/${part(params, "repo")}`;

export const otherActions: Record<string, Direct> = {
  async discord_send_message(params, send) {
    const files = filesOf(params.files);
    const content = said(params, "content");
    if (!content && !files.length) throw new Error("Write a message first.");
    const headers = { Authorization: `Bot ${said(params, "botToken")}` };
    const url = `https://discord.com/api/v10/channels/${part(params, "channelId")}/messages`;
    const data = await send.json(
      url,
      files.length
        ? {
            headers,
            parts: withFiles(
              { payload_json: JSON.stringify({ content }) },
              files,
              (at) => `files[${at}]`,
            ),
          }
        : { headers, json: { content } },
    );
    return { message: "Message sent", files: [], data };
  },
  async telegram_send_document(params, send) {
    const [file] = filesOf(params.files);
    if (!file) throw new Error("Choose a file first.");
    const fields = { chat_id: said(params, "chatId"), caption: said(params, "caption") };
    const { result } = await send.json<{ result: Json }>(
      `https://api.telegram.org/bot${part(params, "botToken").replaceAll("%3A", ":")}/sendDocument`,
      { parts: withFiles(fields, [file], () => "document") },
    );
    return { message: "Document sent", files: [], data: result };
  },
  async resend_send(params, send) {
    const html = params.contentType === "html";
    const tags = names(params.tags).map((each) => {
      const [name = "", value = ""] = each.split(":");
      return { name: name.trim(), value: value.trim() };
    });
    const { id } = await send.json<{ id: string }>("https://api.resend.com/emails", {
      token: said(params, "resendApiKey"),
      json: {
        from: said(params, "fromAddress"),
        to: names(params.to),
        subject: said(params, "subject"),
        [html ? "html" : "text"]: said(params, "body"),
        ...(params.cc ? { cc: names(params.cc) } : {}),
        ...(params.bcc ? { bcc: names(params.bcc) } : {}),
        ...(params.replyTo ? { reply_to: names(params.replyTo) } : {}),
        ...(params.scheduledAt ? { scheduled_at: said(params, "scheduledAt") } : {}),
        ...(tags.length ? { tags } : {}),
      },
    });
    return {
      success: true,
      id,
      to: said(params, "to"),
      subject: said(params, "subject"),
      body: said(params, "body"),
    };
  },
  async sendgrid_send_mail(params, send) {
    const people = (value: unknown) => names(value).map((email) => ({ email }));
    const template = said(params, "templateId");
    const files = filesOf(params.attachments);
    const to = people(params.to);
    if (to.length === 1 && params.toName) Object.assign(to[0]!, { name: said(params, "toName") });
    const region = said(params, "region") === "eu" ? "api.eu.sendgrid.com" : "api.sendgrid.com";
    const { headers } = await send.raw(`https://${region}/v3/mail/send`, {
      token: said(params, "apiKey"),
      json: {
        personalizations: [
          {
            to,
            ...(params.cc ? { cc: people(params.cc) } : {}),
            ...(params.bcc ? { bcc: people(params.bcc) } : {}),
            ...(params.dynamicTemplateData
              ? { dynamic_template_data: asJson(params.dynamicTemplateData) }
              : {}),
          },
        ],
        from: {
          email: said(params, "from"),
          ...(params.fromName ? { name: said(params, "fromName") } : {}),
        },
        ...(params.replyTo
          ? {
              reply_to: {
                email: said(params, "replyTo"),
                ...(params.replyToName ? { name: said(params, "replyToName") } : {}),
              },
            }
          : {}),
        ...(params.subject ? { subject: said(params, "subject") } : {}),
        ...(template ? { template_id: template } : {}),
        ...(params.content
          ? {
              content: [
                {
                  type: said(params, "contentType") || "text/plain",
                  value: said(params, "content"),
                },
              ],
            }
          : {}),
        ...(files.length
          ? {
              attachments: files.map(({ name, mimeType, bytes }) => ({
                content: toBase64(bytes),
                filename: name,
                type: mimeType,
                disposition: "attachment",
              })),
            }
          : {}),
      },
    });
    return {
      success: true,
      messageId: headers["x-message-id"] ?? null,
      to: said(params, "to"),
      subject: said(params, "subject"),
    };
  },
  async github_comment_v2(params, send) {
    const number = part(params, "pullNumber");
    const path = said(params, "path");
    if (!path)
      return send.json(`${repository(params)}/issues/${number}/comments`, {
        ...github(params),
        json: { body: said(params, "body") },
      });
    let commit = said(params, "commitId");
    if (!commit) {
      const pull = await send.json<{ head: { sha: string } }>(
        `${repository(params)}/pulls/${number}`,
        github(params),
      );
      commit = pull.head.sha;
    }
    return send.json(`${repository(params)}/pulls/${number}/comments`, {
      ...github(params),
      json: {
        body: said(params, "body"),
        path,
        commit_id: commit,
        ...(params.line
          ? { line: Number(params.line), side: said(params, "side") || "RIGHT" }
          : { subject_type: "file" }),
      },
    });
  },
  async github_latest_commit_v2(params, send) {
    const branch = encodeURIComponent(said(params, "branch") || "HEAD");
    const { sha, html_url, commit, author, committer } = await send.json<Json>(
      `${repository(params)}/commits/${branch}`,
      github(params),
    );
    return { sha, html_url, commit, author, committer };
  },
  async dropbox_upload(params, send) {
    const [file] = filesOf(params.file);
    let path = said(params, "path").trim();
    const name = said(params, "fileName") || file?.name;
    if (path.endsWith("/") || !path) path = `${path || "/"}${name ?? "file.txt"}`;
    const about = JSON.stringify({
      path: path.startsWith("/") ? path : `/${path}`,
      mode: said(params, "mode") || "add",
      autorename: params.autorename !== false,
      mute: params.mute === true,
    });
    const made = await send.json("https://content.dropboxapi.com/2/files/upload", {
      token: said(params, "accessToken"),
      bytes: file?.bytes ?? utf8(said(params, "fileContent")),
      headers: {
        "Content-Type": "application/octet-stream",
        // A header holds plain letters only.
        "Dropbox-API-Arg": about.replace(
          /[\u007f-\uffff]/g,
          (char) => `\\u${char.charCodeAt(0).toString(16).padStart(4, "0")}`,
        ),
      },
    });
    return { file: made };
  },
};
