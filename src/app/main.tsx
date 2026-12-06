export const startup = (async () => {
  await (
    await import("./HostMain")
  ).startup;
})();
