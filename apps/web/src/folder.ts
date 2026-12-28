export interface LocalFile { file: File; path: string }

/** Chromium returns at most 100 entries in each batch. A partial read must never become an import. */
export async function folderFiles(directory: FileSystemDirectoryEntry, prefix = ""): Promise<LocalFile[]> {
  const reader = directory.createReader();
  const result: LocalFile[] = [];
  for (;;) {
    const entries = await new Promise<FileSystemEntry[]>((resolve, reject) => reader.readEntries(resolve, reject));
    if (!entries.length) return result;
    for (const entry of entries) {
      if (entry.name.startsWith(".")) continue;
      const path = prefix + entry.name;
      if (entry.isDirectory) {
        for (const item of await folderFiles(entry as FileSystemDirectoryEntry, path + "/")) result.push(item);
      } else if (entry.isFile) {
        const file = await new Promise<File>((resolve, reject) => (entry as FileSystemFileEntry).file(resolve, reject));
        result.push({ path, file });
      }
    }
  }
}
