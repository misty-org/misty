window.addEventListener("message", async ({ data }) => {
  if (!data?.misty) return;
  const answer = await chrome.runtime.sendMessage(data).catch((error) => ({ error: String(error) }));
  document.title = `~${JSON.stringify(answer)}`;
});
document.documentElement.dataset.extension = "here";
