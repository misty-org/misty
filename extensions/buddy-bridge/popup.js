const input = document.getElementById("token");
const btn = document.getElementById("save");
const statusEl = document.getElementById("status");

chrome.storage.local.get(["buddyToken"]).then((data) => {
  if (data.buddyToken) input.value = data.buddyToken;
});

btn.addEventListener("click", async () => {
  const token = input.value.trim();
  await chrome.storage.local.set({ buddyToken: token });
  statusEl.textContent = "Testing…";
  chrome.runtime.sendMessage({ type: "ping" }, (res) => {
    if (res?.ok) {
      statusEl.textContent = "Connected to Misty Buddy";
      statusEl.style.color = "#4ade80";
    } else {
      statusEl.textContent = res?.error || `Failed (${res?.status ?? "offline"})`;
      statusEl.style.color = "#f87171";
    }
  });
});
