// What the index knows of a document: its title, the text to search, its links and what is
// wrong with it. Every kind goes through here, so a node of a diagram that names `[[Page]]`
// appears in the backlinks of that page as a link of the text does.
import { inflateRawSync } from "node:zlib";
import { XMLParser } from "fast-xml-parser";
import { parse as parseYaml } from "yaml";

import { diagramBlocks } from "./blocks.ts";
import { FILE_TYPES, IMAGE_TYPES, type Kind, MAX_CONTENT, extensionOf, kindOf, nameOf } from "./kinds.ts";
import { type Link, linksInText, uniqueLinks } from "./links.ts";
import { FRONT_MATTER, isDay } from "./review.ts";

export interface Extraction {
  title: string;
  text: string;
  links: Link[];
  tags: string[];
  /** The day by which someone reads a page again, as `2027-03-01`, when its front matter names one. */
  review: string | null;
  /** Why the content is not a document of its kind. Any problem stops the publication. */
  problems: string[];
}

/** The most a compressed page of draw.io may grow to, so a small file cannot fill the memory. */
const MAX_INFLATED = 16 * 1024 * 1024;

export function extract(kind: Kind, path: string, content: string): Extraction {
  const found: Extraction = { title: nameOf(path), text: "", links: [], tags: [], review: null, problems: [] };
  if (Buffer.byteLength(content) > MAX_CONTENT) {
    found.problems.push("The content is larger than 8 MiB.");
    return found;
  }
  // PostgreSQL stores no NUL in a text.
  if (content.includes("\0")) {
    found.problems.push("The content holds a NUL character.");
    return found;
  }
  try {
    EXTRACTORS[kind](content, found, path);
  } catch (error) {
    found.problems.push(error instanceof Error ? error.message : String(error));
  }
  found.title = found.title.replace(/\s+/g, " ").trim().slice(0, 300) || nameOf(path);
  found.links = uniqueLinks(found.links);
  return found;
}

const EXTRACTORS: Record<Kind, (content: string, found: Extraction, path: string) => void> = {
  page: fromPage,
  "lonely-chart": fromStory,
  excalidraw: fromExcalidraw,
  drawio: fromDrawio,
  bpmn: fromBpmn,
  mermaid: fromMermaid,
  image: fromImage,
  file: fromFile,
};

// Pages

export interface SplitPage {
  data: Record<string, unknown>;
  body: string;
  problem?: string;
}

/** Split a page into its front matter and its body. */
export function splitPage(content: string): SplitPage {
  const match = FRONT_MATTER.exec(content);
  if (!match) return { data: {}, body: content };
  const body = content.slice(match[0].length);
  try {
    const data: unknown = parseYaml(match[1] ?? "", { maxAliasCount: 20 });
    if (data === null || data === undefined) return { data: {}, body };
    if (typeof data !== "object" || Array.isArray(data)) {
      return { data: {}, body, problem: "The front matter is not a list of `key: value`." };
    }
    return { data: data as Record<string, unknown>, body };
  } catch (error) {
    const reason = error instanceof Error ? error.message.split("\n")[0] : String(error);
    return { data: {}, body, problem: `The front matter does not parse: ${reason}` };
  }
}

/** The body without code, where `[[x]]` is an example and not a link. */
export function withoutCode(body: string): string {
  return body
    .replace(/^( {0,3})(`{3,}|~{3,})[^\n]*\n[\s\S]*?(?:^ {0,3}\2[`~]*[ \t]*$|$(?![\s\S]))/gm, "")
    .replace(/(`+)(?!`)[\s\S]*?[^`]\1(?!`)/g, "");
}

function fromPage(content: string, found: Extraction, path: string): void {
  const { data, body, problem } = splitPage(content);
  if (problem) found.problems.push(problem);
  const prose = withoutCode(body);
  const heading = /^#[ \t]+(.+?)[ \t]*#*$/m.exec(prose)?.[1];
  if (typeof data.title === "string" && data.title.trim()) found.title = data.title;
  else if (heading) found.title = heading;
  found.links.push(...linksInText(prose));
  // A diagram written in the page links what its kind links, as a link of the page. The search
  // reads the words of the diagram in the place of its JSON or XML. A Mermaid diagram is
  // words and arrows already, and stays in the text as it is written.
  const before = content.length - body.length;
  let [text, at] = ["", 0];
  for (const block of diagramBlocks(content)) {
    const drawn = extract(block.kind, path, block.content);
    found.links.push(...drawn.links);
    if (block.kind === "mermaid") continue;
    text += body.slice(at, block.start - before) + drawn.text;
    at = block.end - before;
  }
  found.text = text + body.slice(at);
  const tags = Array.isArray(data.tags) ? data.tags : typeof data.tags === "string" ? data.tags.split(",") : [];
  found.tags = [...new Set(tags.map((tag) => String(tag).trim().replace(/^#/, "")).filter(Boolean))];
  if (data.review !== undefined && data.review !== null) {
    if (typeof data.review === "string" && isDay(data.review.trim())) found.review = data.review.trim();
    else found.problems.push("`review` in the front matter is a day such as `2027-03-01`: the day by which someone reads the page again.");
  }
  for (const [key, value] of Object.entries(data)) {
    // `key: [[x]]` without quotes is a list in a list for YAML; read it as it was meant.
    const values = Array.isArray(value) ? value.flat(2) : [value];
    const unquoted = Array.isArray(value) && value.length > 0 && value.every(Array.isArray);
    for (const item of values) {
      if (typeof item !== "string") continue;
      if (unquoted) found.links.push({ target: item, relation: key });
      else found.links.push(...linksInText(item, key));
    }
  }
}

// lonely-chart. The compiler of lonely-chart says whether a story is valid; this only reads
// its words, line by line, because the compiler has no command that lists them.

/**
 * The files a story names, as it writes them: the source of a drawn view and the image of a
 * hook, in both spellings of LCL. The compiler refuses a path that leaves the folder.
 */
export function filesOfStory(content: string): string[] {
  const found = new Set<string>();
  const names = /\b(?:source|image)(?:[ \t]*=[ \t]*|:[ \t]+)(?:"([^"\n]+)"|'([^'\n]+)'|([^\s"'{}[\],<>]+))/g;
  for (const match of content.matchAll(names)) {
    const path = (match[1] ?? match[2] ?? match[3] ?? "").replace(/&amp;/g, "&").replace(/&#38;/g, "&");
    const kind = kindOf(path);
    const inside = !path.startsWith("/") && path.split("/").every((part) => part && part !== "." && part !== "..");
    if (kind && kind !== "page" && kind !== "lonely-chart" && inside) found.add(path);
  }
  return [...found];
}

function fromStory(content: string, found: Extraction): void {
  found.links.push(...filesOfStory(content).map((target) => ({ target, relation: "draws" })));
  if (/^\uFEFF?\s*</.test(content)) return fromXmlStory(content, found);
  const words: string[] = [];
  const keys = /(?:^|[{,\s])(title|description|text|label|note|narration|caption):[ \t]*("(?:[^"\\]|\\.)*"|'[^']*'|[^\n,}]+)/g;
  for (const line of content.split("\n")) {
    const comment = /^\s*#(.*)$/.exec(line);
    if (comment) {
      found.links.push(...linksInText(comment[1] ?? ""));
      continue;
    }
    for (const match of line.matchAll(keys)) {
      const value = (match[2] ?? "").trim().replace(/^(["'])([\s\S]*)\1$/, "$2");
      words.push(value);
      found.links.push(...linksInText(value));
    }
  }
  const title = /^document:[^\n]*\n(?:[ \t]+[^\n]*\n|[ \t]*\n)*?[ \t]+title:[ \t]*([^\n]+)/m.exec(content)?.[1];
  if (title) found.title = title.trim().replace(/^(["'])([\s\S]*)\1$/, "$2");
  found.text = words.join("\n");
}

function fromXmlStory(content: string, found: Extraction): void {
  const words: string[] = [];
  for (const [, comment] of content.matchAll(/<!--([\s\S]*?)-->/g)) found.links.push(...linksInText(comment ?? ""));
  visit(parseXml(content), (name, attributes, text) => {
    if (name === "document" && attributes.title) found.title = attributes.title;
    for (const value of [...["title", "description", "text", "label", "caption"].map((key) => attributes[key]), text]) {
      if (!value?.trim()) continue;
      words.push(value.trim());
      found.links.push(...linksInText(value));
    }
  });
  found.text = words.join("\n");
}

// Mermaid. `[[ ]]` is a shape there, so a link to a page goes in a comment: `%% [[Page]]`.

function fromMermaid(content: string, found: Extraction): void {
  if (!content.trim()) throw new Error("The diagram is empty.");
  for (const [, comment] of content.matchAll(/^\s*%%(?!\{)(.*)$/gm)) found.links.push(...linksInText(comment ?? ""));
  found.text = content.replace(/^\s*%%.*$/gm, "").replace(/[-=.<>|[\](){}]+/g, " ");
}

// Excalidraw

function fromExcalidraw(content: string, found: Extraction): void {
  let drawing: unknown;
  try {
    drawing = JSON.parse(content);
  } catch {
    throw new Error("The drawing is not JSON.");
  }
  const elements = (drawing as { elements?: unknown } | null)?.elements;
  if (!Array.isArray(elements)) throw new Error("The drawing has no list `elements`.");
  const words: string[] = [];
  for (const element of elements as Record<string, unknown>[]) {
    if (!element || typeof element !== "object") throw new Error("An element of the drawing is not an object.");
    if (element.isDeleted) continue;
    for (const key of ["text", "link", "name"]) {
      const value = element[key];
      if (typeof value !== "string") continue;
      if (key !== "link") words.push(value);
      found.links.push(...linksInText(value));
    }
  }
  found.text = words.join("\n");
}

// XML: draw.io and BPMN

type XmlNode = Record<string, unknown>;
const parser = new XMLParser({
  ignoreAttributes: false,
  preserveOrder: true,
  attributeNamePrefix: "",
  parseAttributeValue: false,
  parseTagValue: false,
  processEntities: true,
  htmlEntities: true,
});

function parseXml(content: string): XmlNode[] {
  // No document of these kinds needs one, and an entity can expand without end.
  if (/<!(?:DOCTYPE|ENTITY)/i.test(content)) throw new Error("The XML declares a DOCTYPE or an entity, which is refused.");
  return parser.parse(content, true) as XmlNode[];
}

/** Visit each element of an ordered tree, with its name, its attributes and its own text. */
function visit(nodes: XmlNode[], each: (name: string, attributes: Record<string, string>, text: string) => void): void {
  for (const node of nodes) {
    for (const [name, value] of Object.entries(node)) {
      if (name === ":@" || name === "#text" || !Array.isArray(value)) continue;
      const children = value as XmlNode[];
      const text = children.map((child) => (typeof child["#text"] === "string" ? child["#text"] : "")).join("");
      each(name, (node[":@"] ?? {}) as Record<string, string>, text);
      visit(children, each);
    }
  }
}

function fromDrawio(content: string, found: Extraction): void {
  const tree = parseXml(content);
  const words: string[] = [];
  let known = false;
  const read = (name: string, attributes: Record<string, string>, text: string): void => {
    if (name === "mxfile" || name === "mxGraphModel") known = true;
    if (name === "diagram") {
      if (attributes.name) words.push(attributes.name);
      if (text.trim()) visit(parseXml(inflate(text.trim())), read);
    }
    for (const key of ["value", "label", "tooltip", "link"]) {
      const value = attributes[key];
      if (!value) continue;
      const plain = plainText(value);
      if (key !== "link") words.push(plain);
      found.links.push(...linksInText(plain));
    }
  };
  visit(tree, read);
  if (!known) throw new Error("The diagram has no `mxfile` or `mxGraphModel`.");
  found.text = words.filter(Boolean).join("\n");
}

function inflate(text: string): string {
  try {
    return decodeURIComponent(
      inflateRawSync(Buffer.from(text, "base64"), { maxOutputLength: MAX_INFLATED }).toString("utf8"),
    );
  } catch {
    throw new Error("A compressed page of the diagram cannot be read.");
  }
}

/** The words of a label that may hold HTML. The result is indexed, never rendered. */
function plainText(html: string): string {
  return html
    .replace(/<[^>]*>/g, " ")
    .replace(/&nbsp;/g, " ")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&amp;/g, "&")
    .replace(/\s+/g, " ")
    .trim();
}

function fromBpmn(content: string, found: Extraction): void {
  const words: string[] = [];
  let definitions = false;
  let process = "";
  visit(parseXml(content), (qualified, attributes, text) => {
    const name = qualified.slice(qualified.indexOf(":") + 1);
    if (name === "definitions") definitions = true;
    if ((name === "process" || name === "collaboration") && attributes.name && !process) process = attributes.name;
    const said = [attributes.name, name === "documentation" || name === "text" ? text : ""];
    for (const value of said) {
      if (!value?.trim()) continue;
      words.push(value.trim());
      found.links.push(...linksInText(value));
    }
  });
  if (!definitions) throw new Error("The process has no `definitions` element of BPMN 2.0.");
  if (process) found.title = process;
  found.text = words.join("\n");
}

// Images, held as base64

const SIGNATURES: Readonly<Record<string, (bytes: Buffer) => boolean>> = {
  "image/png": (bytes) => bytes.subarray(0, 8).equals(Buffer.from("89504e470d0a1a0a", "hex")),
  "image/jpeg": (bytes) => bytes.subarray(0, 3).equals(Buffer.from("ffd8ff", "hex")),
  "image/gif": (bytes) => bytes.subarray(0, 4).toString("latin1") === "GIF8",
  "image/webp": (bytes) =>
    bytes.subarray(0, 4).toString("latin1") === "RIFF" && bytes.subarray(8, 12).toString("latin1") === "WEBP",
};

function fromImage(content: string, found: Extraction, path: string): void {
  const type = IMAGE_TYPES[extensionOf(path)] ?? "";
  if (!SIGNATURES[type]?.(Buffer.from(content, "base64"))) {
    throw new Error(`The content is not an image of the type ${type}, in base64.`);
  }
}

// Files, held as base64

const ZIPPED = (bytes: Buffer): boolean => bytes.subarray(0, 4).equals(Buffer.from("504b0304", "hex"));
/** Text is whatever reads as UTF-8 and has no byte that only a program writes. */
const TEXT = (bytes: Buffer): boolean => !bytes.includes(0) && readable(bytes) !== null;

const FILE_SIGNATURES: Readonly<Record<string, (bytes: Buffer) => boolean>> = {
  ".pdf": (bytes) => bytes.subarray(0, 5).toString("latin1") === "%PDF-",
  ".docx": ZIPPED, ".xlsx": ZIPPED, ".pptx": ZIPPED, ".odt": ZIPPED, ".ods": ZIPPED, ".odp": ZIPPED, ".zip": ZIPPED,
  ".csv": TEXT, ".txt": TEXT,
};

function readable(bytes: Buffer): string | null {
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  } catch {
    return null;
  }
}

/**
 * A file is what its name says, by the first bytes that each format always has. The wiki does
 * not open it. A table or a text is also read, so that the search finds its words.
 */
function fromFile(content: string, found: Extraction, path: string): void {
  if (content.length % 4 !== 0 || !/^[A-Za-z0-9+/]*={0,2}$/.test(content)) {
    throw new Error("The content of a file is its bytes, in base64.");
  }
  const extension = extensionOf(path);
  const bytes = Buffer.from(content, "base64");
  if (!FILE_SIGNATURES[extension]?.(bytes)) {
    throw new Error(`The content is not a file of the type ${FILE_TYPES[extension]}.`);
  }
  if (extension === ".csv" || extension === ".txt") found.text = readable(bytes) ?? "";
}
