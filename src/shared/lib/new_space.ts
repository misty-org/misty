export const newSpaceEvent = "misty:new-space";

export function requestNewSpace(): void {
  window.dispatchEvent(new CustomEvent(newSpaceEvent));
}
