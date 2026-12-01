declare const sendToHost: (message: string) => boolean;
declare const shortcutToken: string;
if (window === window.top) {
  let fullscreenReported = false;
  const reportFullscreen = () => {
    const active = !!(document.fullscreenElement || (document as any).webkitFullscreenElement);
    if (active === fullscreenReported) return;
    if (sendToHost('{"token":"' + shortcutToken + '","fullscreen":' + (active ? 'true' : 'false') + '}'))
      fullscreenReported = active;
  };
  document.addEventListener('fullscreenchange', reportFullscreen, true);
  document.addEventListener('webkitfullscreenchange', reportFullscreen, true);
}
