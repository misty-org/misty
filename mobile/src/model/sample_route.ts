// What the invented server's routes share. Delete this file when the real client lands.

// Each route knows what its own request holds.
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Body = Record<string, any>;
export type Route = [method: string, path: RegExp, answer: (body: Body, ...parts: string[]) => unknown];

export const refuse = (message: string, status: number) => Object.assign(new Error(message), { status });
export const now = () => new Date().toISOString();
