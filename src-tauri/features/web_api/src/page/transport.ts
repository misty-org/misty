declare const __WEB_API_CAPABILITIES__: unknown;
(() => {
  if (window.top !== window) return;
  const internals = window.__TAURI_INTERNALS__;
  const invoke =
    internals && typeof internals.invoke === 'function' ? internals.invoke.bind(internals) : null;
  const PageDOMException = window.DOMException;
  const PageTypeError = TypeError;

  const toError = (error) => {
    const name = error && typeof error.name === 'string' ? error.name : 'UnknownError';
    const message = error && typeof error.message === 'string' ? error.message : String(error);
    return name === 'TypeError' ? new PageTypeError(message) : new PageDOMException(message, name);
  };

  const call = (cap, method, args) =>
    invoke
      ? invoke('plugin:web-api|call', {
          request: { v: 1, cap, method, args: args === undefined ? null : args },
        }).catch((error) => {
          throw toError(error);
        })
      : Promise.reject(new PageDOMException('The web API is not available in this view.', 'NotSupportedError'));

  const signal = (cap, method, args) => {
    call(cap, method, args).catch(() => {});
  };

  __WEB_API_CAPABILITIES__
})();
