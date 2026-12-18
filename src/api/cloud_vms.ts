export function fetchCloudVM(url: string, init: RequestInit): Promise<Response> {
  return fetch(url, init);
}
