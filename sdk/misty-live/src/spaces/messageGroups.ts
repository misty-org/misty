/** What decides whether a message stands under the one before it. Times are in milliseconds. */
export type GroupedMessage = { author: string; at: number; reply?: boolean };

const together = 7 * 60_000;

export const isSameDay = (a: number, b: number) =>
  new Date(a).toDateString() === new Date(b).toDateString();

/** Whether a message goes on from the one before, so its author isn't named again. */
export const goesOn = (before: GroupedMessage | undefined, message: GroupedMessage) =>
  before !== undefined &&
  !message.reply &&
  before.author === message.author &&
  message.at >= before.at &&
  message.at - before.at <= together &&
  isSameDay(before.at, message.at);
