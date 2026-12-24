// The inputs of `engine.mjs`: the formulas, the samples of code and the diagrams that the Node
// libraries and the interpreter of the Rust server are both asked about. They were written for
// the spike that showed that the three libraries run inside QuickJS, and are kept here.

/** Formulas of every kind: the shapes people write, wrong ones, and what KaTeX must refuse. */
export const formulas = {
  "an error whose message cuts a character in two": "&copy; $a^2$ = \u{1F600}",
  "an error whose message starts with half of a character": "\u{1F600}\u{1F600}\u{1F600}\u{1F600}\u{1F600}\u{1F600}\u{1F600}\u{1F600}a\u{1F600}\u{1F600}\u{1F600}\u{1F600}\u{1F600}\u{1F600}\u{1F600}\u{1F600} & b",
  "fraction": "\\frac{a+b}{c-d}",
  "nested fractions": "\\cfrac{1}{1+\\cfrac{1}{1+\\cfrac{1}{x}}}",
  "quadratic": "x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}",
  "sum and limits": "\\sum_{i=1}^{n} i^2 = \\frac{n(n+1)(2n+1)}{6}",
  "integral": "\\int_{-\\infty}^{\\infty} e^{-x^2}\\,dx = \\sqrt{\\pi}",
  "limit": "\\lim_{x \\to 0} \\frac{\\sin x}{x} = 1",
  "matrix": "\\begin{pmatrix} a & b \\\\ c & d \\end{pmatrix} \\begin{bmatrix} 1 & 0 \\\\ 0 & 1 \\end{bmatrix}",
  "determinant": "\\begin{vmatrix} a & b \\\\ c & d \\end{vmatrix} = ad - bc",
  "aligned": "\\begin{aligned} a &= b + c \\\\ &= d + e + f \\\\ x^2 &\\le y \\end{aligned}",
  "align environment": "\\begin{align} a &= b \\\\ c &= d \\end{align}",
  "cases": "f(x) = \\begin{cases} x^2 & \\text{if } x \\ge 0 \\\\ -x & \\text{otherwise} \\end{cases}",
  "greek": "\\alpha\\beta\\gamma\\delta\\epsilon\\varepsilon\\zeta\\eta\\theta\\lambda\\mu\\pi\\rho\\sigma\\tau\\phi\\chi\\psi\\omega \\Gamma\\Delta\\Theta\\Lambda\\Sigma\\Phi\\Psi\\Omega",
  "fonts": "\\mathbb{R} \\subset \\mathbb{C},\\ \\mathcal{L} \\mathfrak{g} \\mathbf{v} \\mathrm{d}x \\mathsf{T} \\mathtt{code} \\boldsymbol{\\nabla}",
  "accents": "\\hat{x} \\bar{y} \\vec{v} \\dot{a} \\ddot{a} \\tilde{n} \\widehat{abc} \\overline{AB} \\underbrace{a+b}_{n} \\overrightarrow{AB}",
  "delimiters": "\\left( \\frac{1}{2} \\right) \\left[ x \\right] \\left\\{ \\frac{a}{b} \\right\\} \\left\\langle \\psi \\middle| \\phi \\right\\rangle \\big( \\Big( \\bigg( \\Bigg(",
  "roots and powers": "\\sqrt[3]{x^2 + y^2} + e^{i\\pi} + 2^{2^{2^2}} + x_{i_{j_k}}",
  "binomial and operators": "\\binom{n}{k} = \\frac{n!}{k!(n-k)!} \\quad \\operatorname{argmax}_x f(x) \\quad a \\bmod b \\quad \\prod_{p} \\frac{1}{1-p^{-s}}",
  "arrows and relations": "A \\xrightarrow{f} B \\implies a \\neq b \\approx c \\equiv d \\leq e \\in S \\cup T \\cap \\emptyset \\not\\subset U",
  "text and unicode": "\\text{Olá, São Paulo: } E = mc^2 \\text{ é ω} \\quad \\unicode{x2603}",
  "colors and boxes": "\\color{red}{x} + \\textcolor{#00ff00}{y} + \\colorbox{yellow}{z} + \\boxed{a^2} + \\cancel{b}",
  "sizes (maxSize)": "\\rule{500em}{500em} \\kern{100em} \\Huge A \\tiny b \\raisebox{50em}{c}",
  "chemistry-like": "\\mathrm{H_2O} \\rightleftharpoons \\mathrm{H^+} + \\mathrm{OH^-}",
  "array with lines": "\\begin{array}{c|cc} & a & b \\\\ \\hline 1 & x & y \\\\ 2 & z & w \\end{array}",
  "macro defined inside": "\\def\\foo#1{#1^2} \\foo{x} + \\foo{y} \\newcommand{\\bar}[2]{#1 \\cdot #2} \\bar{a}{b}",
  "wrong: unclosed brace": "\\frac{a}{b",
  "wrong: unknown command": "\\notacommand{x} + 1",
  "wrong: bad environment": "\\begin{nothing} a \\end{nothing}",
  "wrong: double superscript": "x^2^3",
  "refused: href javascript": "\\href{javascript:alert(1)}{x}",
  "refused: href https": "\\href{https://example.com/}{link}",
  "refused: url": "\\url{https://example.com/}",
  "refused: htmlClass and includegraphics": "\\htmlClass{evil}{x} \\htmlStyle{color:red}{y} \\includegraphics{https://example.com/a.png}",
  "maxExpand: macro that expands forever": "\\def\\x{\\x\\x} \\x",
  "maxExpand: mutual recursion": "\\def\\a{\\b}\\def\\b{\\a} \\a",
  "console: message": "a \\message{said by a formula} b",
  "console: errmessage": "a \\errmessage{an error said by a formula} b",
  "console: show": "\\show\\frac x",
  "html to escape": "a < b > c \\& d \\text{<script>alert(1)</script>}",
  "empty": "",
  "only spaces": "   ",
  "comment and percent": "a % a comment\n + b \\% c",
};

/** A sample for each language of `highlight.js/lib/common`, by the name highlight.js gives it. */
export const code = {
  xml: `<?xml version="1.0"?>\n<!-- a comment -->\n<note id="1"><to>Tove</to><![CDATA[x < y]]></note>\n<script>let a = "<b>";</script>\n`,
  bash: `#!/bin/bash\nset -euo pipefail\nfor f in *.txt; do\n  echo "file: $f" | grep -v '^#' > "/tmp/\${f%.txt}.out"\ndone\n`,
  c: `#include <stdio.h>\n/* comment */\nint main(int argc, char **argv) {\n  printf("%d\\n", argc > 1 ? 1 : 0);\n  return 0;\n}\n`,
  cpp: `#include <vector>\ntemplate <typename T>\nclass Box { public: explicit Box(T v) : v_(std::move(v)) {} T v_; };\nint main() { std::vector<int> a{1, 2}; for (auto &x : a) x <<= 1; return a.size(); }\n`,
  csharp: `using System;\nnamespace App {\n  public record Point(int X, int Y);\n  class Program { static async Task Main(string[] args) { var p = new Point(1, 2); Console.WriteLine($"{p.X} & {p.Y}"); } }\n}\n`,
  css: `@media (max-width: 600px) {\n  .card > a:hover::before { color: #ff0000; margin: 0 auto !important; content: "<"; }\n}\n:root { --gap: 4px; }\n`,
  markdown: `# Title\n\nSome *emphasis*, **strong** and \`code\`.\n\n- item [link](https://example.com)\n\n> quote\n\n\`\`\`js\nlet a = 1;\n\`\`\`\n`,
  diff: `--- a/file.txt\n+++ b/file.txt\n@@ -1,3 +1,3 @@\n-old line <b>\n+new line & more\n context\n`,
  ruby: `# comment\nclass Greeter\n  def initialize(name) = @name = name\n  def greet; puts "Hello, #{@name}!" if @name =~ /\\w+/; end\nend\nGreeter.new(:world).greet\n`,
  go: `package main\n\nimport "fmt"\n\ntype Pair[T any] struct{ A, B T }\n\nfunc main() {\n\tch := make(chan int, 1)\n\tgo func() { ch <- 1 }()\n\tfmt.Printf("%d\\n", <-ch)\n}\n`,
  graphql: `query Hero($id: ID!) {\n  hero(id: $id) { name ... on Droid { primaryFunction } friends @include(if: true) { name } }\n}\n`,
  ini: `; comment\n[section]\nkey = value\nnumber = 42\npath = "/usr/local/bin"\n[other.sub]\nflag = true\n`,
  java: `package app;\nimport java.util.List;\n/** doc */\npublic final class Main {\n  @Override public String toString() { return "x" + List.of(1, 2).size(); }\n  public static void main(String[] args) throws Exception { System.out.println(new Main()); }\n}\n`,
  javascript: `import fs from "node:fs";\n// comment\nexport async function* gen(a = 1, ...rest) {\n  const re = /ab+c/gi, t = \`x \${a + 1} y\`;\n  for await (const x of rest) yield x?.y ?? 0n;\n}\nclass A extends B { #p = 1; static s = () => <div className="x">{a}</div>; }\n`,
  json: `{\n  "name": "x",\n  "list": [1, 2.5, -3e10, true, false, null],\n  "nested": { "a": "b \\" c <d>" }\n}\n`,
  kotlin: `package app\nimport kotlin.math.max\ndata class P(val x: Int, var y: String? = null)\nsuspend fun main() {\n  val p = P(1)\n  println("x=\${p.x} y=\${p.y ?: "none"}")\n  when (p.x) { in 1..3 -> Unit; else -> throw Exception() }\n}\n`,
  less: `@color: #4D926F;\n.mixin(@a; @b: 2px) { width: (@a + @b); }\n#header { color: darken(@color, 10%); .nav { &:hover { .mixin(1px); } } }\n`,
  lua: `-- comment\nlocal function fact(n)\n  if n <= 1 then return 1 end\n  return n * fact(n - 1)\nend\nlocal t = { a = 1, ["b"] = [[long\nstring]] }\nprint(fact(5), #t, t.a .. "x")\n`,
  makefile: `CC := gcc\nSRC = $(wildcard *.c)\n.PHONY: all clean\nall: $(SRC:.c=.o)\n\t@echo "built $@"\n%.o: %.c\n\t$(CC) -c $< -o $@\n`,
  perl: `#!/usr/bin/perl\nuse strict;\nmy %h = (a => 1, b => 2);\nforeach my $k (sort keys %h) { print "$k=$h{$k}\\n" if $k =~ m/^[ab]$/; }\nsub f { return shift // 0; }\n`,
  objectivec: `#import <Foundation/Foundation.h>\n@interface Foo : NSObject\n@property (nonatomic, copy) NSString *name;\n- (void)sayHello:(NSString *)to;\n@end\n@implementation Foo\n- (void)sayHello:(NSString *)to { NSLog(@"Hello %@", to); }\n@end\n`,
  php: `<?php\nnamespace App;\n/** doc */\nfinal class User { public function __construct(private readonly string $name) {} public function hi(): string { return "Hi {$this->name}" . PHP_EOL; } }\necho (new User('a'))->hi();\n?>\n`,
  "php-template": `<ul>\n<?php foreach ($items as $item): ?>\n  <li class="x"><?= htmlspecialchars($item) ?></li>\n<?php endforeach; ?>\n</ul>\n`,
  plaintext: `Just some text <with> & "characters" that must be escaped.\nSecond line.\n`,
  python: `import asyncio\nfrom dataclasses import dataclass\n\n@dataclass\nclass P:\n    x: int = 0\n\nasync def main(*args, **kw) -> None:\n    """doc"""\n    p = P(x=1)\n    print(f"{p.x!r:>4} {'<&>'}", [i ** 2 for i in range(3) if i % 2 == 0])\n\nasyncio.run(main())\n`,
  "python-repl": `>>> a = [1, 2]\n>>> for x in a:\n...     print(x)\n1\n2\n>>> "<&>"\n'<&>'\n`,
  r: `# comment\nf <- function(x, ...) {\n  y <- x %>% sapply(function(i) i^2)\n  if (is.na(y[1])) NULL else mean(y, na.rm = TRUE)\n}\ndf <- data.frame(a = 1:3, b = c("x", "y", "z"))\n`,
  rust: `use std::collections::HashMap;\n/// doc\n#[derive(Debug, Clone)]\npub struct P<'a, T: Copy> { x: &'a T }\nimpl<'a, T: Copy> P<'a, T> {\n    pub async fn get(&self) -> Result<T, Box<dyn std::error::Error>> { Ok(*self.x) }\n}\nfn main() { let m: HashMap<&str, u8> = HashMap::new(); println!("{:?} {}", m, 1_000u64 as f32 / 2.5e3); }\n`,
  scss: `$gap: 4px;\n@mixin pad($x: 1) { padding: $gap * $x; }\n.card { @include pad(2); &__title { color: darken(#336699, 10%); &:hover { color: red; } } }\n@each $n in a, b { .#{$n} { width: 10% } }\n`,
  shell: `$ echo "hello"\nhello\n$ ls -la | grep foo > out.txt\n# root prompt\n# apt-get install -y curl\n`,
  sql: `-- comment\nSELECT u.id, COUNT(*) AS n\nFROM users u LEFT JOIN orders o ON o.user_id = u.id\nWHERE u.name LIKE 'a%' AND o.total >= 10.5\nGROUP BY u.id HAVING COUNT(*) > 1 ORDER BY n DESC LIMIT 10;\nINSERT INTO t (a, b) VALUES (1, '<x>');\n`,
  swift: `import Foundation\n@MainActor\nstruct P<T: Hashable>: Codable where T: Codable { let x: T; var y: Int? = nil }\nfunc f(_ a: Int, b: String = "x") async throws -> [String: Int] { guard a > 0 else { throw E.bad }; return ["\\(b)": a] }\n`,
  yaml: `# comment\nname: example\nversion: 1.2\nlist:\n  - a\n  - b: {c: 1, d: [2, 3]}\nanchor: &x "quoted <s>"\nref: *x\nmulti: |\n  line one\n  line two\n`,
  typescript: `import type { A } from "./a";\nenum E { X = 1, Y }\ninterface P<T extends object = {}> { readonly x: T; y?: string }\nexport abstract class C<T> implements P<T> {\n  constructor(public readonly x: T, private n: number = 0) {}\n  @log() method<K extends keyof T>(k: K): T[K] | undefined { return this.x[k] as T[K]; }\n}\ndeclare function f(a: unknown): a is string;\nconst t = \`a\${1 as const}b\` satisfies string;\n`,
  vbnet: `Imports System\n' comment\nModule Program\n  Sub Main(args As String())\n    Dim x As Integer = 5\n    If x > 3 Then Console.WriteLine("Hello & <World>") End If\n  End Sub\nEnd Module\n`,
  wasm: `(module\n  ;; comment\n  (func $add (param $a i32) (param $b i32) (result i32)\n    local.get $a\n    local.get $b\n    i32.add)\n  (export "add" (func $add)))\n`,
};

/** A TypeScript file of about `lines` lines, of the shapes real code has. */
export function longTypeScript(lines) {
  const out = [`import { readFile } from "node:fs/promises";`, `import type { Config } from "./config";`, ``];
  let i = 0;
  while (out.length < lines) {
    out.push(
      `/** The service number ${i}: it reads <things> & "writes" them. */`,
      `export interface Item${i}<T extends Record<string, unknown> = {}> {`,
      `  readonly id: number;`,
      `  name?: string | null;`,
      `  tags: Array<\`tag-\${string}\`>;`,
      `  data: T;`,
      `}`,
      ``,
      `export class Service${i} implements Disposable {`,
      `  static #count = ${i};`,
      `  private readonly items = new Map<number, Item${i}>();`,
      `  constructor(private readonly config: Config, public limit = 0x${(i * 7919).toString(16)}) {}`,
      `  async load(path: string): Promise<Item${i}[]> {`,
      `    const text = await readFile(path, "utf8"); // read it whole`,
      `    const rows = text.split(/\\r?\\n/g).filter((line) => !/^\\s*#/.test(line));`,
      `    return rows.map((row, index) => ({ id: index, name: row.trim() || null, tags: [\`tag-\${index}\`], data: {} }));`,
      `  }`,
      `  find<K extends keyof Item${i}>(key: K, value: Item${i}[K]): Item${i} | undefined {`,
      `    for (const item of this.items.values()) if (item[key] === value) return item;`,
      `    return undefined;`,
      `  }`,
      `  [Symbol.dispose](): void { this.items.clear(); Service${i}.#count -= 1; }`,
      `}`,
      ``,
      `export const enum Level${i} { Low = ${i}, High = ${i} << 2, Top = 1e${i % 9} }`,
      `export function total${i}(...values: number[]): number { return values.reduce((a, b) => a + b, 0) / (values.length || 1); }`,
      ``,
    );
    i += 1;
  }
  return out.slice(0, lines).join("\n") + "\n";
}

// One valid text for each kind of diagram that mermaid 13.0.0 lists in
// dist/generated/registry.gen.js, then the wrong ones and the long one.
export const valid = {
  "flowchart": "flowchart LR\n  A[Start] --> B{Choice}\n  B -->|yes| C(Done)\n  B -->|no| D[[Again]]\n  D --> A\n",
  "graph": "graph TD\n  A --> B\n  subgraph one\n    B --> C\n  end\n",
  "flowchart-elk": "flowchart-elk TD\n  A --> B\n  B --> C\n",
  "swimlane": "swimlane LR\n  A --> B\n",
  "sequenceDiagram": "sequenceDiagram\n  participant A as Alice\n  participant B as Bob\n  A->>B: Hello\n  activate B\n  B-->>A: Hi\n  deactivate B\n  Note over A,B: A note\n  loop Every minute\n    A->>B: Ping\n  end\n",
  "classDiagram": "classDiagram\n  class Animal {\n    +String name\n    +eat() void\n  }\n  class Dog\n  Animal <|-- Dog\n  Dog : +bark()\n",
  "stateDiagram-v2": "stateDiagram-v2\n  [*] --> Idle\n  Idle --> Running : start\n  Running --> Idle : stop\n  state Running {\n    [*] --> Fast\n    Fast --> Slow\n  }\n  Running --> [*]\n",
  "stateDiagram": "stateDiagram\n  [*] --> A\n  A --> [*]\n",
  "erDiagram": "erDiagram\n  CUSTOMER ||--o{ ORDER : places\n  ORDER ||--|{ LINE : contains\n  CUSTOMER {\n    string name\n    int id PK\n  }\n",
  "gantt": "gantt\n  title A plan\n  dateFormat YYYY-MM-DD\n  section First\n  Task one :a1, 2026-01-01, 30d\n  Task two :after a1, 20d\n",
  "pie": "pie title Pets\n  \"Dogs\" : 386\n  \"Cats\" : 85\n  \"Rats\" : 15\n",
  "journey": "journey\n  title My day\n  section Morning\n    Make tea: 5: Me\n    Go to work: 1: Me, Cat\n",
  "gitGraph": "gitGraph\n  commit\n  branch develop\n  checkout develop\n  commit\n  checkout main\n  merge develop\n  commit\n",
  "mindmap": "mindmap\n  root((mind))\n    Origins\n      Long history\n    Tools\n      Pen\n",
  "timeline": "timeline\n  title History\n  2002 : LinkedIn\n  2004 : Facebook : Google\n  2005 : YouTube\n",
  "quadrantChart": "quadrantChart\n  title Reach and engagement\n  x-axis Low Reach --> High Reach\n  y-axis Low Engagement --> High Engagement\n  quadrant-1 We should expand\n  quadrant-2 Need to promote\n  quadrant-3 Re-evaluate\n  quadrant-4 May be improved\n  Campaign A: [0.3, 0.6]\n  Campaign B: [0.45, 0.23]\n",
  "xychart-beta": "xychart-beta\n  title \"Sales\"\n  x-axis [jan, feb, mar]\n  y-axis \"Revenue\" 4000 --> 11000\n  bar [5000, 6000, 7500]\n  line [5000, 6000, 7500]\n",
  "sankey-beta": "sankey-beta\n\nA,B,10\nA,C,5\nB,D,7\n",
  "block-beta": "block-beta\n  columns 3\n  a b c\n  d:2 e\n  a --> d\n",
  "architecture-beta": "architecture-beta\n  group api(cloud)[API]\n  service db(database)[Database] in api\n  service server(server)[Server] in api\n  db:L -- R:server\n",
  "packet-beta": "packet-beta\n  0-15: \"Source Port\"\n  16-31: \"Destination Port\"\n  32-63: \"Sequence Number\"\n",
  "kanban": "kanban\n  Todo\n    [Create documents]\n    docs[Write the blog]\n  id7[In progress]\n    id6[Draw a diagram]\n",
  "requirementDiagram": "requirementDiagram\n  requirement test_req {\n    id: 1\n    text: the test text.\n    risk: high\n    verifymethod: test\n  }\n  element test_entity {\n    type: simulation\n  }\n  test_entity - satisfies -> test_req\n",
  "C4Context": "C4Context\n  title System Context\n  Person(customer, \"Customer\", \"A customer\")\n  System(bank, \"Bank\", \"The bank\")\n  Rel(customer, bank, \"Uses\")\n",
  "C4Container": "C4Container\n  title Containers\n  Person(customer, \"Customer\")\n  Container(app, \"App\", \"Rust\", \"Serves\")\n  Rel(customer, app, \"Uses\", \"HTTPS\")\n",
  "c4-beta": "c4-beta context\n  person customer \"Customer\" \"A customer\"\n  softwareSystem bank \"Bank\"\n  customer --> bank : \"Uses\"\n",
  "info": "info\n",
  "radar-beta": "radar-beta\n  title Grades\n  axis m[\"Math\"], s[\"Science\"], e[\"English\"]\n  curve a[\"Alice\"]{85, 90, 80}\n  curve b[\"Bob\"]{70, 75, 85}\n  max 100\n  min 0\n",
  "treemap-beta": "treemap-beta\n\"Category A\"\n    \"Item A1\": 10\n    \"Item A2\": 20\n\"Category B\"\n    \"Item B1\": 15\n",
  "treeView-beta": "treeView-beta\n  \"src\"\n    \"main.rs\"\n    \"lib.rs\"\n  \"Cargo.toml\"\n",
  "ishikawa-beta": "ishikawa-beta\n  Blurry photo\n    Process\n      Out of focus\n    User\n      Shaky hands\n",
  "venn-beta": "venn-beta\n  title Skills\n  set A[\"Design\"]\n  set B[\"Code\"]\n  union A,B[\"Both\"]\n",
  "wardley-beta": "wardley-beta\ntitle Tea Shop\nanchor Business [0.95, 0.63]\ncomponent Cup of Tea [0.79, 0.61]\ncomponent Kettle [0.43, 0.35]\nBusiness -> Cup of Tea\nCup of Tea -> Kettle\n",
  "railroad-beta": "railroad-beta\n  greeting = sequence(terminal(\"hello\"), nonterminal(\"name\")) ;\n  name = choice(terminal(\"world\"), terminal(\"there\")) ;\n",
  "railroad-ebnf": "railroad-ebnf\n  greeting = \"hello\" , name ;\n  name = \"world\" | \"there\" ;\n",
  "railroad-abnf": "railroad-abnf\n  greeting = \"hello\" name ;\n  name = \"world\" / \"there\" ;\n",
  "railroad-peg": "railroad-peg\n  greeting <- \"hello\" name ;\n  name <- \"world\" / \"there\" ;\n",
  "cynefin-beta": "cynefin-beta\n  title Strategy\n  complex\n    \"Market research\"\n  clear\n    \"Standard pricing\"\n",
  "usecase": "usecase\n  actor User\n  User --> Login\n  User --> \"Log out\"\n",
  "eventmodeling": "eventmodeling\n  tf 01 ui CartScreen\n  tf 02 cmd AddItem\n  tf 03 evt ItemChanged\n",
  "agentflow": "agentflow LR\n  A[Plan] --> B[Write]\n  B --x C[Stop]\n",
  "json": "json\n{\n  \"name\": \"Apple\",\n  \"calories\": 52,\n  \"ripe\": true\n}\n",
  "yaml": "yaml\nname: Apple\ncalories: 52\nripe: true\n",
  "zenuml": "zenuml\n  title Demo\n  Alice->John: Hello John, how are you?\n  John->Alice: Great!\n",
};

/** Texts that are not `kind + valid body`: wrong syntax, no kind, nothing, and config in front. */
export const other = {
  "error: flowchart arrow": "flowchart LR\n  A[Start] --> \n  --> B\n",
  "error: flowchart bracket": "flowchart TD\n  A[Start --> B\n",
  "error: sequence arrow": "sequenceDiagram\n  Alice-?>Bob: Hello\n  Bob->>: no one\n",
  "error: class brace": "classDiagram\n  class Animal {\n    +String name\n",
  "error: pie value": "pie\n  \"Dogs\" : many\n",
  "error: gantt task": "gantt\n  dateFormat YYYY-MM-DD\n  section A\n  Task a1, 2026-01-01\n",
  "gantt odd date (valid for parse)": "gantt\n  dateFormat YYYY-MM-DD\n  section A\n  Task :a1, not-a-date, 30x\n",
  "error: state arrow": "stateDiagram-v2\n  [*] ---> \n  --> x y z :\n",
  "error: er cardinality": "erDiagram\n  CUSTOMER ||--o{ : places\n",
  "error: json": "json\n{ \"a\": , }\n",
  "unknown first line": "notADiagram\n  A --> B\n",
  "unknown: plain sentence": "This is only a sentence, not a diagram.",
  "empty": "",
  "blank": "  \n\n",
  "front matter": "---\ntitle: A title\nconfig:\n  theme: dark\n---\nflowchart LR\n  A --> B\n",
  "front matter wrong yaml": "---\ntitle: [unclosed\n---\nflowchart LR\n  A --> B\n",
  "directive": "%%{init: {\"theme\": \"forest\"}}%%\nflowchart LR\n  A --> B\n",
  "comment first": "%% a comment\nsequenceDiagram\n  A->>B: hi\n",
  "unicode labels": "flowchart LR\n  A[\"Olá, São Paulo ✓ 日本語\"] --> B[\"😀 emoji\"]\n",
  "html in label": "flowchart LR\n  A[\"<b>bold</b> & <script>alert(1)</script>\"] --> B\n",
};

/** A valid flowchart of `count` nodes, each joined to the next, and a few joined across. */
export function longFlowchart(count) {
  const lines = ["flowchart TD"];
  for (let i = 0; i < count; i++) lines.push(`n${i}-->n${(i + 1) % count}`);
  return lines.join("\n") + "\n";
}
/** The same with a label on each node: 2,000 of them pass mermaid's limit of 50,000 characters. */
export function longLabelledFlowchart(count) {
  const lines = ["flowchart TD"];
  for (let i = 0; i < count; i++) lines.push(`  n${i}["Node ${i}"] --> n${(i + 1) % count}`);
  for (let i = 0; i < count; i += 97) lines.push(`  n${i} -.->|skip ${i}| n${(i * 7 + 13) % count}`);
  return lines.join("\n") + "\n";
}
export function longSequence(count) {
  const lines = ["sequenceDiagram"];
  for (let i = 0; i < count; i++) lines.push(`  P${i % 20}->>P${(i + 1) % 20}: message ${i}`);
  return lines.join("\n") + "\n";
}
