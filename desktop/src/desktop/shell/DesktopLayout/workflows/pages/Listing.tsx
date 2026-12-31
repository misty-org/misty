import { useMemo, useState, type ReactNode } from "react";
import { ArrowDown, ArrowUp } from "lucide-react";
import {
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  PaneLoading,
  Pressable,
  RowActions,
  SearchField,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
  Text,
  type FramedPageColumn,
} from "@misty-ui/desktop";

export interface Column<Item> {
  title: string;
  /** What it shows. The first column opens the row. */
  show(item: Item): ReactNode;
  /** What its rows are put in order by, when its title is pressed. */
  sort?(item: Item): string | number;
}

/** The items in the order of the column that was pressed last; first up, then down, then as they came. */
function useSorted<Item>(items: readonly Item[] | undefined, columns: readonly Column<Item>[]) {
  const [order, setOrder] = useState<{ title: string; down: boolean } | null>(null);
  const by = columns.find(({ title }) => title === order?.title)?.sort;
  const sorted = useMemo(() => {
    if (!items || !by) return items;
    const compare = (a: Item, b: Item) => {
      const [one, other] = [by(a), by(b)];
      return typeof one === "number" && typeof other === "number"
        ? one - other
        : String(one).localeCompare(String(other), undefined, { numeric: true });
    };
    return items.toSorted((a, b) => (order?.down ? compare(b, a) : compare(a, b)));
    // A column's `sort` is made anew on every render, but only its title says which one it is.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [items, order]);
  const press = (title: string) =>
    setOrder((now) =>
      now?.title !== title ? { title, down: false } : now.down ? null : { title, down: true },
    );
  return { sorted, order, press };
}

/** One of the page's lists as a table: a search, its buttons, then a row for each thing. */
export function Listing<Item extends { id: string }>({
  title,
  tabs,
  items,
  problem,
  reload,
  columns,
  search,
  onSearch,
  actions,
  empty,
  onOpen,
  menu,
  more,
  end,
  selected,
  body,
}: {
  title: string;
  /** The other lists of the same place. */
  tabs?: ReactNode;
  items: readonly Item[] | undefined;
  problem?: string;
  reload(): void;
  columns: readonly Column<Item>[];
  search: string;
  onSearch(search: string): void;
  actions?: ReactNode;
  /** What stands there when there is nothing yet. */
  empty: ReactNode;
  onOpen?(item: Item): void;
  menu?(item: Item): ReactNode;
  /** After the last row. */
  more?: ReactNode;
  end?: FramedPageColumn;
  selected?: string;
  /** Stands in place of the table. */
  body?: ReactNode;
}) {
  const { sorted, order, press } = useSorted(items, columns);
  return (
    <FramedPage
      end={end}
      autoSaveId={end ? "misty.workflow-lists" : undefined}
      header={
        <FramedBar
          aria-label={title}
          start={
            <>
              {tabs}
              <SearchField
                aria-label={`Search ${title.toLowerCase()}`}
                placeholder={`Search ${title.toLowerCase()}`}
                value={search}
                onChange={(event) => onSearch(event.target.value)}
              />
            </>
          }
        >
          {actions}
        </FramedBar>
      }
    >
      {problem && !items ? (
        <ErrorState
          title={`${title} couldn’t load`}
          line={problem}
          explain
          action={{ label: "Try again", onClick: reload }}
        />
      ) : !items ? (
        <PaneLoading label={`Opening ${title.toLowerCase()}`} />
      ) : body ? (
        body
      ) : !items.length ? (
        search ? (
          <EmptyState title="Nothing matches" />
        ) : (
          empty
        )
      ) : (
        <div className="misty-scrollbar-rounded h-full overflow-y-auto px-3 pb-6">
          <Table>
            <TableHeader>
              <TableRow>
                {columns.map(({ title: name, sort }) => {
                  const own = order?.title === name ? order : null;
                  return (
                    <TableHead
                      key={name}
                      aria-sort={own ? (own.down ? "descending" : "ascending") : undefined}
                    >
                      {sort ? (
                        <Pressable
                          wash="text"
                          className="flex items-center gap-1"
                          onClick={() => press(name)}
                        >
                          {name}
                          {own ? own.down ? <ArrowDown /> : <ArrowUp /> : null}
                        </Pressable>
                      ) : (
                        name
                      )}
                    </TableHead>
                  );
                })}
                {menu ? <TableHead aria-label="Actions" /> : null}
              </TableRow>
            </TableHeader>
            <TableBody>
              {(sorted ?? items).map((item) => (
                <TableRow
                  key={item.id}
                  className="group/row"
                  data-state={selected === item.id ? "selected" : undefined}
                >
                  {columns.map((column, index) => (
                    <TableCell key={column.title} className="max-w-80">
                      {index === 0 && onOpen ? (
                        <Pressable
                          wash="text"
                          className="flex w-full min-w-0 items-center gap-2 text-left"
                          onClick={() => onOpen(item)}
                        >
                          {column.show(item)}
                        </Pressable>
                      ) : (
                        column.show(item)
                      )}
                    </TableCell>
                  ))}
                  {menu ? (
                    <TableCell className="w-10">
                      <RowActions label="Actions">{menu(item)}</RowActions>
                    </TableCell>
                  ) : null}
                </TableRow>
              ))}
            </TableBody>
          </Table>
          {more}
        </div>
      )}
    </FramedPage>
  );
}

export const Name = ({ children }: { children: string }) => (
  <Text size="control" weight="medium">
    {children}
  </Text>
);

export const Quiet = ({ children }: { children: ReactNode }) => (
  <Text size="meta" tone="muted" className="tabular-nums">
    {children}
  </Text>
);

/** The things whose name has what was searched for. */
export const matching = <Item extends { name: string }>(
  items: readonly Item[] | undefined,
  search: string,
): readonly Item[] | undefined => {
  const word = search.trim().toLowerCase();
  return word ? items?.filter(({ name }) => name.toLowerCase().includes(word)) : items;
};

export function sizeText(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}
