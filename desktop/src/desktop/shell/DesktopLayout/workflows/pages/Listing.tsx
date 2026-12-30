import type { ReactNode } from "react";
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
} from "@misty/ui";

export interface Column<Item> {
  title: string;
  /** What it shows. The first column opens the row. */
  show(item: Item): ReactNode;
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
                {columns.map((column) => (
                  <TableHead key={column.title}>{column.title}</TableHead>
                ))}
                {menu ? <TableHead aria-label="Actions" /> : null}
              </TableRow>
            </TableHeader>
            <TableBody>
              {items.map((item) => (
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
