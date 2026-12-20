import {
  type ColumnDef,
  flexRender,
  getCoreRowModel,
  getSortedRowModel,
  type RowData,
  type SortingState,
  useReactTable,
} from '@tanstack/react-table';
import { useState } from 'react';

declare module '@tanstack/react-table' {
  // The type parameters must match the library's declaration.
  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  interface ColumnMeta<TData extends RowData, TValue> {
    /** Right-align the column's cells and header. */
    isNumeric?: boolean;
  }
}

/** Props of {@link DataTable}. */
export type DataTableProps<T> = {
  /**
   * Column definitions.
   *
   * @remarks
   * `any` for the value type: columns of different value types cannot share
   * one array type otherwise (a known react-table limitation).
   */
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  columns: ColumnDef<T, any>[];
  /** Rows. */
  data: T[];
  /** Stable row key. */
  getRowId: (row: T) => string;
  /** Called when the player clicks a row. */
  onRowClick?: (row: T) => void;
  /** Key of the highlighted row. */
  selectedRowId?: string | null;
  /** Shown instead of the table when there are no rows. */
  emptyText: string;
  /** Accessible name of the table. */
  label: string;
};

/** A sortable table; click a header to sort by it. */
export function DataTable<T>({
  columns,
  data,
  getRowId,
  onRowClick,
  selectedRowId,
  emptyText,
  label,
}: DataTableProps<T>) {
  const [sorting, setSorting] = useState<SortingState>([]);
  // React Compiler cannot memoise this hook's result; that is expected.
  // eslint-disable-next-line react-hooks/incompatible-library
  const table = useReactTable({
    data,
    columns,
    state: { sorting },
    onSortingChange: setSorting,
    getRowId: (row) => getRowId(row),
    getCoreRowModel: getCoreRowModel(),
    getSortedRowModel: getSortedRowModel(),
  });

  if (data.length === 0) {
    return <p className="empty">{emptyText}</p>;
  }
  return (
    <table className="data-table" aria-label={label}>
      <thead>
        {table.getHeaderGroups().map((group) => (
          <tr key={group.id}>
            {group.headers.map((header) => {
              const sorted = header.column.getIsSorted();
              return (
                <th
                  key={header.id}
                  className={header.column.columnDef.meta?.isNumeric ? 'numeric' : undefined}
                  aria-sort={
                    sorted === 'asc' ? 'ascending' : sorted === 'desc' ? 'descending' : undefined
                  }
                  onClick={header.column.getToggleSortingHandler()}
                >
                  {flexRender(header.column.columnDef.header, header.getContext())}
                  {sorted === 'asc' ? ' ▲' : sorted === 'desc' ? ' ▼' : ''}
                </th>
              );
            })}
          </tr>
        ))}
      </thead>
      <tbody>
        {table.getRowModel().rows.map((row) => (
          <tr
            key={row.id}
            className={row.id === selectedRowId ? 'selected' : undefined}
            onClick={onRowClick ? () => onRowClick(row.original) : undefined}
          >
            {row.getVisibleCells().map((cell) => (
              <td
                key={cell.id}
                className={cell.column.columnDef.meta?.isNumeric ? 'numeric' : undefined}
              >
                {flexRender(cell.column.columnDef.cell, cell.getContext())}
              </td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}
