// A receipt cannot safely identify either copy of a repeated ID.
export function readUniqueLibrary<T extends {id:string}>(key:string, valid:(row:unknown)=>row is T) {
  return readLibrary(key, valid, row => (row as {id?:unknown} | null)?.id);
}

// Listing can skip unreadable rows. Writes require the complete, unchanged
// snapshot so a partial read never becomes the new library by accident.
export function readLibrary<T>(
  key: string, valid: (row: unknown) => row is T, rowId: (row: unknown) => unknown,
  salvage?: (row: unknown) => T | undefined,
) {
  const raw = localStorage.getItem(key);
  let parsed: unknown;
  try { parsed = JSON.parse(raw ?? '[]'); } catch { /* Keep the original bytes. */ }
  const rows: T[] = [];
  // Keep salvageable rows out of the active library until the user agrees
  // to recovery and the original bytes have been backed up.
  const recovered: T[] = [];
  let salvaged = 0;
  const duplicates = (items: unknown[]) => {
    const seen = new Set<string>(), repeated = new Set<string>();
    for (const row of items) {
      const id = rowId(row);
      if (typeof id !== 'string') continue;
      if (seen.has(id)) repeated.add(id);
      seen.add(id);
    }
    return repeated;
  };
  if (Array.isArray(parsed)) {
    const repeated = duplicates(parsed);
    for (const row of parsed) {
      // An unreadable sibling might still own this identity. Never let
      // flattening a damaged combination give it another copy's receipts.
      const id = rowId(row);
      if (typeof id === 'string' && repeated.has(id)) continue;
      if (valid(row)) {
        rows.push(row);
        recovered.push(row);
      } else {
        const candidate = salvage?.(row);
        if (candidate !== undefined && valid(candidate)) {
          recovered.push(candidate);
          salvaged++;
        }
      }
    }
  }
  const damaged = !Array.isArray(parsed) || rows.length !== parsed.length;
  const current = () => localStorage.getItem(key) === raw;
  const write = (next: T[]) => {
    const text = JSON.stringify(next);
    if (damaged || !next.every(valid) || duplicates(next).size || !current()) throw new Error();
    localStorage.setItem(key, text);
    return text;
  };
  const backup = (i: number) => key + '.backup.' + i;
  const originals = () => {
    const copies: string[] = [];
    for (let i = 0; ; i++) {
      const previous = localStorage.getItem(backup(i));
      if (previous === null) return copies;
      copies.push(previous);
    }
  };
  function recover() {
    if (!damaged || raw === null || duplicates(recovered).size || !current()) throw new Error();
    const copies = originals();
    const index = copies.includes(raw) ? copies.indexOf(raw) : copies.length;
    const dest = backup(index);
    if (localStorage.getItem(dest) === null) localStorage.setItem(dest, raw);
    if (localStorage.getItem(dest) !== raw || !current()) throw new Error();
    localStorage.setItem(key, JSON.stringify(recovered));
  }
  return {raw, rows, damaged, salvaged, current, write, originals, recover};
}
