const events = [];
const note = (name) => (info) => events.push([name, typeof info === "object" ? (info.tabId ?? info.id) : info]);
chrome.tabs.onActivated.addListener(note("activated"));
chrome.tabs.onCreated.addListener(note("created"));
chrome.tabs.onRemoved.addListener(note("removed"));
chrome.windows.onFocusChanged.addListener(note("focus"));

const brief = ({ id, url, active, windowId }) => ({ id, url, active, windowId });
const ops = {
  all: async () => (await chrome.tabs.query({})).map(brief),
  front: async () => (await chrome.tabs.query({ active: true, lastFocusedWindow: true })).map(brief),
  current: async () => (await chrome.tabs.query({ active: true, currentWindow: true })).map(brief),
  windows: async () => (await chrome.windows.getAll()).map(({ id, type, focused }) => ({ id, type, focused })),
  events: async () => events.splice(0),
  me: async (_, sender) => brief(sender.tab),
  create: async (url) => brief(await chrome.tabs.create({ url })),
  background: async (url) => brief(await chrome.tabs.create({ url, active: false })),
  small: async (url) => (await chrome.windows.create({ url, type: "popup", width: 420, height: 520 })).type,
  remove: async (id) => (await chrome.tabs.remove(id), "removed"),
  activate: async (id) => brief(await chrome.tabs.update(id, { active: true })),
  focus: async (id) => (await chrome.windows.update(id, { focused: true })).focused,
  capture: async () => (await chrome.tabs.captureVisibleTab()).length,
  store: async () => {
    await chrome.storage.local.set({ kept: 7 });
    return (await chrome.storage.local.get("kept")).kept;
  },
  badge: async () => {
    await chrome.action.setBadgeText({ text: "3" });
    return chrome.action.getBadgeText({});
  },
  inject: async (_, sender) =>
    (await chrome.scripting.executeScript({ target: { tabId: sender.tab.id }, func: () => location.host }))[0].result,
  popup: async () => (await chrome.action.openPopup(), "opened"),
  popupSaw: async () => (await chrome.storage.local.get("popup")).popup ?? null,
  options: async () => (await chrome.runtime.openOptionsPage(), "opened"),
};
chrome.runtime.onMessage.addListener(({ misty, arg }, sender, answer) => {
  Promise.resolve()
    .then(() => ops[misty](arg, sender))
    .then(answer, (error) => answer({ error: String(error) }));
  return true;
});
