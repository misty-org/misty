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

const mail = "https://gmail.googleapis.com/gmail/v1/users/me";
const drive = "https://www.googleapis.com/drive/v3/files";

interface Kept {
  id: string;
  threadId?: string;
  labelIds?: string[];
}

const token = (params: Params) => said(params, "accessToken");
const line = (text: string) => text.replace(/[\r\n]+/g, " ").trim();
// eslint-disable-next-line no-control-regex
const coded = (text: string) =>
  /[^\x20-\x7e]/.test(text) ? `=?UTF-8?B?${toBase64(utf8(text))}?=` : text;
const wrapped = (bytes: Uint8Array) => toBase64(bytes).replace(/.{76}/g, "$&\r\n");

/** An address keeps its own shape; only the name before it is coded. */
const addresses = (value: unknown) =>
  names(value)
    .map(line)
    .map((each) => {
      const named = /^(.*?)\s*<([^<>]+)>$/.exec(each);
      return named?.[1] ? `${coded(named[1])} <${named[2]}>` : each;
    })
    .join(", ");

async function written(params: Params, send: Sender) {
  let subject = said(params, "subject");
  let threadId = said(params, "threadId") || undefined;
  const heads: string[] = [];
  const answered = said(params, "replyToMessageId");
  if (answered) {
    const kept = await send.json<
      Kept & { payload?: { headers?: { name: string; value: string }[] } }
    >(
      `${mail}/messages/${encodeURIComponent(answered)}?format=metadata&metadataHeaders=Message-ID&metadataHeaders=References&metadataHeaders=Subject`,
      { token: token(params) },
    );
    const head = (name: string) =>
      line(kept.payload?.headers?.find((each) => each.name.toLowerCase() === name)?.value ?? "");
    const of = head("message-id");
    if (of)
      heads.push(
        `In-Reply-To: ${of}`,
        `References: ${[head("references"), of].filter(Boolean).join(" ")}`,
      );
    threadId ??= kept.threadId;
    subject ||= head("subject").replace(/^(?!re:)/i, "Re: ");
  }
  const to = addresses(params.to);
  if (!to) throw new Error("Say who the email is for.");
  heads.unshift(`To: ${to}`);
  for (const [name, key] of [
    ["Cc", "cc"],
    ["Bcc", "bcc"],
    ["Reply-To", "replyTo"],
  ] as const) {
    const list = addresses(params[key]);
    if (list) heads.push(`${name}: ${list}`);
  }
  heads.push(`Subject: ${coded(line(subject))}`, "MIME-Version: 1.0");
  const kind = params.contentType === "html" ? "text/html" : "text/plain";
  const body = `Content-Type: ${kind}; charset="UTF-8"\r\nContent-Transfer-Encoding: base64\r\n\r\n${wrapped(utf8(said(params, "body")))}`;
  const files = filesOf(params.attachments);
  let text = `${heads.join("\r\n")}\r\n${body}`;
  if (files.length) {
    const mark = `misty-${crypto.randomUUID()}`;
    const parts = files.map(
      ({ name, mimeType, bytes }) =>
        `Content-Type: ${mimeType}\r\nContent-Disposition: attachment; filename*=UTF-8''${encodeURIComponent(name)}\r\nContent-Transfer-Encoding: base64\r\n\r\n${wrapped(bytes)}`,
    );
    text = `${heads.join("\r\n")}\r\nContent-Type: multipart/mixed; boundary="${mark}"\r\n\r\n${[body, ...parts].map((each) => `--${mark}\r\n${each}\r\n`).join("")}--${mark}--`;
  }
  const raw = toBase64(utf8(text)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  return { raw, ...(threadId ? { threadId } : {}) };
}

const kept = ({ id, threadId, labelIds }: Kept) => ({ id, threadId, labelIds: labelIds ?? [] });

const labels =
  (change: (params: Params) => { add?: string[]; remove?: string[] }): Direct =>
  async (params, send) => {
    const { add = [], remove = [] } = change(params);
    return kept(
      await send.json<Kept>(`${mail}/messages/${part(params, "messageId")}/modify`, {
        token: token(params),
        json: { addLabelIds: add, removeLabelIds: remove },
      }),
    );
  };

const drafted =
  (edit: boolean): Direct =>
  async (params, send) => {
    const draft = await send.json<{ id: string; message?: Kept }>(
      edit ? `${mail}/drafts/${part(params, "draftId")}` : `${mail}/drafts`,
      {
        method: edit ? "PUT" : "POST",
        token: token(params),
        json: { message: await written(params, send) },
      },
    );
    return {
      draftId: draft.id,
      messageId: draft.message?.id,
      threadId: draft.message?.threadId,
      labelIds: draft.message?.labelIds ?? [],
    };
  };

/** What Google's own files are read as. */
const readAs: Record<string, string> = {
  "application/vnd.google-apps.document": "text/plain",
  "application/vnd.google-apps.spreadsheet": "text/csv",
  "application/vnd.google-apps.presentation": "text/plain",
  "application/vnd.google-apps.drawing": "image/png",
  "application/vnd.google-apps.script": "application/vnd.google-apps.script+json",
};

const about = (params: Params, send: Sender) =>
  send.json<{ name: string; mimeType: string; parents?: string[] }>(
    `${drive}/${part(params, "fileId")}?fields=*&supportsAllDrives=true`,
    { token: token(params) },
  );

async function exported(params: Params, send: Sender, mimeType: string) {
  const { bytes } = await send.raw(
    `${drive}/${part(params, "fileId")}/export?mimeType=${encodeURIComponent(mimeType)}`,
    { token: token(params) },
  );
  return bytes;
}

export const googleActions: Record<string, Direct> = {
  async gmail_send_v2(params, send) {
    const json = await written(params, send);
    return kept(await send.json<Kept>(`${mail}/messages/send`, { token: token(params), json }));
  },
  gmail_draft_v2: drafted(false),
  gmail_edit_draft_v2: drafted(true),
  gmail_move_v2: labels((params) => ({
    add: names(params.addLabelIds),
    remove: names(params.removeLabelIds),
  })),
  gmail_mark_read_v2: labels(() => ({ remove: ["UNREAD"] })),
  gmail_mark_unread_v2: labels(() => ({ add: ["UNREAD"] })),
  gmail_archive_v2: labels(() => ({ remove: ["INBOX"] })),
  gmail_unarchive_v2: labels(() => ({ add: ["INBOX"] })),
  gmail_add_label_v2: labels((params) => ({ add: names(params.labelIds) })),
  gmail_remove_label_v2: labels((params) => ({ remove: names(params.labelIds) })),
  async gmail_delete_v2(params, send) {
    // It goes to the trash, where the person can still get it back.
    const url = `${mail}/messages/${part(params, "messageId")}/trash`;
    return kept(await send.json<Kept>(url, { method: "POST", token: token(params) }));
  },
  async google_drive_upload(params, send) {
    const [file] = filesOf(params.file);
    const wanted = said(params, "mimeType") || file?.mimeType || "text/plain";
    const own = wanted.startsWith("application/vnd.google-apps.");
    const type =
      file?.mimeType ??
      (own ? (wanted.endsWith("spreadsheet") ? "text/csv" : "text/plain") : wanted);
    const folder = said(params, "folderId") || said(params, "folderSelector");
    const mark = `misty-${crypto.randomUUID()}`;
    const about = {
      name: said(params, "fileName"),
      mimeType: wanted,
      ...(folder ? { parents: [folder] } : {}),
    };
    const bytes = file?.bytes ?? utf8(said(params, "content"));
    const text = `--${mark}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n${JSON.stringify(about)}\r\n--${mark}\r\nContent-Type: ${line(type)}\r\nContent-Transfer-Encoding: base64\r\n\r\n${wrapped(bytes)}\r\n--${mark}--`;
    const made = await send.json(
      "https://www.googleapis.com/upload/drive/v3/files?uploadType=multipart&supportsAllDrives=true&fields=*",
      {
        token: token(params),
        text,
        headers: { "Content-Type": `multipart/related; boundary=${mark}` },
      },
    );
    return { file: made };
  },
  async google_drive_download(params, send) {
    const metadata = await about(params, send);
    const own = metadata.mimeType.startsWith("application/vnd.google-apps.");
    const type = own
      ? said(params, "mimeType") || readAs[metadata.mimeType] || "application/pdf"
      : metadata.mimeType;
    const bytes = own
      ? await exported(params, send, type)
      : (
          await send.raw(`${drive}/${part(params, "fileId")}?alt=media&supportsAllDrives=true`, {
            token: token(params),
          })
        ).bytes;
    return { file: fileValue(said(params, "fileName") || metadata.name, type, bytes), metadata };
  },
  async google_drive_export(params, send) {
    const type = said(params, "mimeType");
    const metadata = await about(params, send);
    const bytes = await exported(params, send, type);
    return {
      file: fileValue(said(params, "fileName") || metadata.name, type, bytes),
      exportedMimeType: type,
    };
  },
  async google_drive_move(params, send) {
    const change = new URLSearchParams({
      addParents: said(params, "destinationFolderId"),
      supportsAllDrives: "true",
      fields: "id,name,mimeType,webViewLink,parents,createdTime,modifiedTime,owners,size",
    });
    if (params.removeFromCurrent !== false) {
      const { parents } = await about(params, send);
      if (parents?.length) change.set("removeParents", parents.join(","));
    }
    const file = await send.json(`${drive}/${part(params, "fileId")}?${change}`, {
      method: "PATCH",
      token: token(params),
      json: {},
    });
    return { file };
  },
};
