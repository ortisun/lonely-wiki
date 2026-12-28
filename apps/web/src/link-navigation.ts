/** Whether a plain click belongs to the in-app router instead of the browser. */
export function takesLink(href: string | null, target: string | null, download: boolean): boolean {
  if (!href?.startsWith("/") || href.startsWith("//") || href.startsWith("/api/") || download) return false;
  return !target || target.toLowerCase() === "_self";
}
