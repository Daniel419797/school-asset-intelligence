export function downloadCsvFile(filename: string, rows: readonly (readonly unknown[])[]) {
  const escapeCell = (value: unknown) => '"' + String(value ?? "").replaceAll('"', '""') + '"';
  const csv = "\uFEFF" + rows.map((row) => row.map(escapeCell).join(",")).join("\r\n");
  const url = URL.createObjectURL(new Blob([csv], { type: "text/csv;charset=utf-8" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  document.body.appendChild(link);
  link.click();
  link.remove();
  URL.revokeObjectURL(url);
}
