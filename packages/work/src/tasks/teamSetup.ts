/** A list with `item` in place of the one that has its ID, or after them all when it is new. */
export const withSaved = <Item extends { id: string }>(
  list: readonly Item[],
  item: Item,
): Item[] =>
  item.id ? list.map((other) => (other.id === item.id ? item : other)) : [...list, item];
