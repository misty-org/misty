// Chrome's tab bar isn't here, so an extension's own page can't ask it which tab is open. These
// few calls answer for Misty's Browser instead. Everything else is Chromium's own.
(() => {
  const tabs = globalThis.chrome?.tabs;
  if (location.protocol !== "chrome-extension:" || !tabs) return;
  const page = __PAGE__;
  const own = __MISTY_TAB_IDENTIFIER__;
  const answer = (promise, done) => {
    if (typeof done !== "function") return promise;
    promise.then(done, () => done());
  };
  const get = tabs.get.bind(tabs);
  let found;
  const find = async () => {
    const here = await tabs.getCurrent();
    if (!here || !page) return null;
    // Chromium numbers tabs as it makes them, so the page is this many before this one.
    const guess = here.id - (own - page.identifier);
    for (let step = 0; step < 24; step += 1)
      for (const id of step ? [guess - step, guess + step] : [guess]) {
        if (id === here.id) continue;
        const tab = await get(id).catch(() => null);
        if (tab && (!tab.url || tab.url === page.url)) return tab;
      }
    return null;
  };
  const shown = async () => {
    const tab = await (found ??= find());
    if (!tab) return [];
    return [
      { ...tab, active: true, highlighted: true, selected: true, index: 0, windowId: 1 },
    ];
  };
  const only = async (info) => {
    if (info?.active === false || info?.highlighted === false) return [];
    return shown();
  };
  const open = async (url) => {
    const target = new URL(url ?? "about:blank", location.href);
    if (target.protocol === location.protocol) location.assign(target);
    else window.open(target.href, "_blank");
    return { id: -1, url: target.href, active: true };
  };
  const replace = (on, name, value) => {
    try {
      Object.defineProperty(on, name, { value, configurable: true, writable: true });
    } catch {}
  };
  replace(tabs, "query", (info, done) => answer(only(info), done));
  replace(tabs, "create", (info, done) => answer(open(info?.url), done));
  const window_ = { id: 1, focused: true, type: "normal", state: "normal", incognito: false };
  if (chrome.windows)
    for (const name of ["getCurrent", "getLastFocused"])
      replace(chrome.windows, name, (...args) => {
        const done = args.find((arg) => typeof arg === "function");
        const answered = args[0]?.populate
          ? shown().then((list) => ({ ...window_, tabs: list }))
          : Promise.resolve(window_);
        return answer(answered, done);
      });
  const options = chrome.runtime.getManifest();
  const settings = options.options_ui?.page ?? options.options_page;
  replace(chrome.runtime, "openOptionsPage", (done) =>
    answer(settings ? open(chrome.runtime.getURL(settings)) : Promise.resolve(), done),
  );
})();
