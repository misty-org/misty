/** Reads a file by its address, such as a picture or a download that isn't on Misty's server. */
export async function readWebFile(address: string): Promise<Blob> {
  const response = await fetch(address);
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  return response.blob();
}
