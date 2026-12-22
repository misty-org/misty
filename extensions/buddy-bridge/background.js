const BRIDGE_URL = "http://127.0.0.1:47821";

async function getToken() {
  const data = await chrome.storage.local.get(["buddyToken"]);
  return typeof data.buddyToken === "string" ? data.buddyToken.trim() : "";
}

async function postJson(path, body) {
  const token = await getToken();
  if (!token) return { ok: false, error: "Not paired" };
  try {
    const res = await fetch(`${BRIDGE_URL}${path}`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${token}`,
      },
      body: JSON.stringify(body),
    });
    return { ok: res.ok, status: res.status };
  } catch (err) {
    return { ok: false, error: String(err) };
  }
}

chrome.runtime.onMessage.addListener((msg, sender, sendResponse) => {
  if (!msg || typeof msg !== "object") return false;
  if (msg.type === "anchor_update") {
    void postJson("/v1/anchor", {
      ...msg.payload,
      tabUrl: sender.tab?.url,
      tabTitle: sender.tab?.title,
    }).then(sendResponse);
    return true;
  }
  if (msg.type === "heartbeat") {
    void postJson("/v1/heartbeat", {
      url: sender.tab?.url || msg.url || "",
      title: sender.tab?.title || msg.title || "",
    }).then(sendResponse);
    return true;
  }
  if (msg.type === "ping") {
    void (async () => {
      const token = await getToken();
      if (!token) return sendResponse({ ok: false, error: "Paste pairing token" });
      try {
        const res = await fetch(`${BRIDGE_URL}/v1/ping`, {
          headers: { Authorization: `Bearer ${token}` },
        });
        sendResponse({ ok: res.ok, status: res.status });
      } catch (e) {
        sendResponse({ ok: false, error: String(e) });
      }
    })();
    return true;
  }
  return false;
});
