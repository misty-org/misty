
export async function readAssetBytes(src: string): Promise<number[] | null> {
  const res = await fetch(src);
  return res.ok ? Array.from(new Uint8Array(await res.arrayBuffer())) : null;
}
