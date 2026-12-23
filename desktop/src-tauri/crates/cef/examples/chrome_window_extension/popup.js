chrome.tabs.query({ active: true, currentWindow: true }).then(([tab]) => {
  document.getElementById("tab").textContent = tab?.url ?? "no tab";
  chrome.storage.local.set({ popup: tab?.url ?? "no tab" });
});
