// A file of the person's machine as the wiki keeps it: its bytes in base64.
import { t } from "./words.ts";

export function base64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(",")[1] ?? "");
    reader.onerror = () => reject(reader.error ?? new Error(t("{name} cannot be read.", { name: file.name })));
    reader.readAsDataURL(file);
  });
}
