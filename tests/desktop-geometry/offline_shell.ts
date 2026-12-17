// The production drawer and panel run with ephemeral state and no native calls.
export const hasTauriInternals = () => false;
export const enableModernWindowStyle = async () => {};
export const setTrafficLightsVisible = async () => {};
export const trafficLightOffsetDefault = { x: 0, y: 0 };
export const trafficLightRestY = 10;
export const setBrowserPointerTrackingEnabled = () => {};
export const setBrowserWebviewsSuspended = () => {};
export function createDeviceSetting<T>(props: { defaults: T }) {
  return {
    getState: () => ({ value: props.defaults, set() {} }),
    subscribe: () => () => {},
  };
}
