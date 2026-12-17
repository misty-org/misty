// Adapted from Orca shared/native-chat/input/queued-messages/queued-message-edit-lease.ts.
// MIT, Copyright (c) 2026 Lovecast Inc., see NOTICE.
export const QUEUED_EDIT_LEASE_RENEW_MS = 30_000;
const lifetime = 4 * QUEUED_EDIT_LEASE_RENEW_MS;

export type EditStamp = { edit_id: string; expected_revision: string };
export type HoldRequest = EditStamp & { action: "acquire" | "renew" | "release" };
export type HoldResponse = { status: "held" | "expired" | "changed" | "busy" | "released" };
export type HoldState = "waiting" | "held" | "changed" | "busy" | "offline";
export type QueuedEditor = {
  revision: string;
  request(input: HoldRequest): Promise<HoldResponse>;
  save(text: string, stamp: EditStamp): Promise<void>;
};

export function startQueuedEditLease(editor: QueuedEditor, onState: (next: HoldState) => void) {
  const stamp = { edit_id: crypto.randomUUID(), expected_revision: editor.revision };
  let timer: ReturnType<typeof setTimeout> | undefined;
  let ended = false;
  let started = false;
  let saving = false;
  let validUntil = 0;
  let state: HoldState = "waiting";
  let chain = Promise.resolve();
  function status(next: HoldState) {
    state = next;
    if (!ended) onState(next);
  }
  function later(action: "acquire" | "renew") {
    clearTimeout(timer);
    timer = setTimeout(() => send(action), QUEUED_EDIT_LEASE_RENEW_MS);
  }
  function send(action: "acquire" | "renew") {
    clearTimeout(timer);
    chain = chain.then(async () => {
      if (ended) return;
      const before = Date.now();
      let answer: HoldResponse;
      started = true;
      try {
        answer = await editor.request({ ...stamp, action });
      } catch {
        if (ended) return;
        status("offline");
        later("acquire");
        return;
      }
      if (ended) return;
      if (answer?.status === "held" && Date.now() < before + lifetime) {
        // Count elapsed time from before the request, including transport delay.
        validUntil = before + lifetime;
        status("held");
        later("renew");
      } else if (answer?.status === "expired" && action === "renew") {
        status("waiting");
        send("acquire");
      } else if (answer?.status === "changed" || answer?.status === "busy") {
        status(answer.status);
      } else {
        status("offline");
        later("acquire");
      }
    });
  }
  function retry() {
    if (ended || saving || (state !== "offline" && state !== "busy")) return;
    status("waiting");
    send("acquire");
  }
  send("acquire");
  return {
    retry,
    save(text: string) {
      const unavailable = "The edit hold changed. Check the queue before saving.";
      if (ended || saving || state !== "held") return Promise.reject(Error(unavailable));
      saving = true;
      const attempt = chain.then(async () => {
        if (ended || state !== "held") throw Error(unavailable);
        if (Date.now() >= validUntil) {
          status("waiting");
          send("acquire");
          throw Error(unavailable);
        }
        try {
          await editor.save(text, stamp);
        } catch {
          // The response could have been lost after a successful write.
          // Revalidate the same revision before the person can retry.
          if (!ended) {
            status("offline");
            later("acquire");
          }
          throw Error("Couldn’t confirm the edit. Check the queue before saving again.");
        }
      });
      chain = attempt.catch(() => undefined);
      return attempt.finally(() => {
        saving = false;
      });
    },
    end() {
      if (ended) return;
      ended = true;
      clearTimeout(timer);
      // As in Orca, release follows an in-flight acquire, renew or save.
      // A disconnected client has the bounded server timeout as a fallback.
      if (started)
        void chain
          .then(() => editor.request({ ...stamp, action: "release" }))
          .catch(() => undefined);
    },
  };
}
