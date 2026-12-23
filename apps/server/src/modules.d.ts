// The package of the notes of a page comes without its types.
declare module "markdown-it-footnote" {
  import type MarkdownIt from "markdown-it";

  const footnote: MarkdownIt.PluginSimple;
  export default footnote;
}
