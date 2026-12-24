// The addresses that the wiki tells when something happens: who names them, what a body must
// be, the address that is kept, and the message that the wiki sends when the owner tests one.
// The other side is a server that this file starts on this machine.
//
// The secret of an address is random, and tools/compare/compare.mjs masks only the tokens that
// start with `lw_` and `lwt_`. So the answer that shows a secret is asked here, outside `ask`,
// and what it said goes into the lines to compare as the note of a request to `/health`.
import { createHmac } from "node:crypto";
import { createServer } from "node:http";

export default async function webhooks({ ask, base, ownerToken }) {
  // The other side: it keeps what it was sent, and answers what the path says.
  const received = [];
  const other = createServer((request, response) => {
    const chunks = [];
    request.on("data", (chunk) => chunks.push(chunk));
    request.on("end", () => {
      received.push({ method: request.method, path: request.url, headers: request.headers, body: Buffer.concat(chunks).toString("utf8") });
      if (request.url === "/fails") return response.writeHead(500).end("no");
      if (request.url === "/moved") return response.writeHead(302, { location: "/ok" }).end();
      if (request.url === "/gone") return response.writeHead(410).end("a long answer ".repeat(10_000));
      return response.writeHead(200, { "content-type": "text/plain" }).end("ok");
    });
  });
  await new Promise((done) => other.listen(0, "127.0.0.1", done));
  const there = `http://127.0.0.1:${other.address().port}`;
  // A port of this machine where nothing listens.
  const closed = createServer();
  await new Promise((done) => closed.listen(0, "127.0.0.1", done));
  const nowhere = `http://127.0.0.1:${closed.address().port}/`;
  await new Promise((done) => closed.close(done));

  try {
    const owner = (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie;
    const made = await ask("POST", "/api/access", { cookie: owner, body: { name: "Bia Reis", kind: "person", role: "editor" } });
    const bia = (await ask("POST", "/api/session", { body: { token: made.json.token } })).cookie;

    // Who names an address.
    await ask("GET", "/api/webhooks");
    await ask("GET", "/api/webhooks", { cookie: bia });
    await ask("POST", "/api/webhooks", { cookie: bia, body: { url: "https://a.test/", events: ["published"] } });
    await ask("POST", "/api/webhooks/1/test", { cookie: bia });
    await ask("DELETE", "/api/webhooks/1", { cookie: bia });
    await ask("GET", "/api/webhooks", { cookie: owner });
    await ask("HEAD", "/api/webhooks", { cookie: owner });
    await ask("PUT", "/api/webhooks", { cookie: owner });

    // What a body must be, and the address that is refused.
    for (const body of [
      {}, null, "x", { url: "https://a.test/" }, { events: ["published"] }, { url: 5, events: ["published"] }, { url: "https://a.test/", events: "published" },
      { url: "https://a.test/", events: [5] }, { url: "https://a.test/", events: Array(11).fill("published") }, { url: "https://a.test/", events: [] },
      { url: "https://a.test/", events: ["other"] }, { url: "ftp://a.test/", events: ["published"] }, { url: "file:///etc/passwd", events: ["published"] },
      { url: "not an address", events: ["published"] }, { url: "https://user:secret@a.test/", events: ["published"] }, { url: "https://user@a.test/", events: ["published"] },
      { url: `https://a.test/${"x".repeat(2000)}`, events: ["published"] }, { url: "", events: ["published"] }, { url: "//a.test/", events: ["published"] },
    ]) await ask("POST", "/api/webhooks", { cookie: owner, body });
    await ask("POST", "/api/webhooks", { cookie: owner, raw: "{not json" });

    // An answer with a secret, asked outside `ask`: what it says, with the secret hidden.
    const secrets = new Map();
    async function name(body) {
      const response = await fetch(`${base}/api/webhooks`, { method: "POST", headers: { cookie: owner, "content-type": "application/json" }, body: JSON.stringify(body) });
      const text = await response.text();
      const json = JSON.parse(text);
      if (typeof json.secret === "string") secrets.set(json.id, json.secret);
      const shown = { status: response.status, type: response.headers.get("content-type"), keys: Object.keys(json), id: json.id, secret: /^lwh_[\w-]{32}$/.test(json.secret ?? "") ? "<secret>" : json.secret };
      await ask("GET", "/health", { note: `named ${JSON.stringify(body)} -> ${JSON.stringify(shown)}` });
      return json.id;
    }
    const ok = await name({ url: `${there}/ok`, events: ["comment", "published", "comment", "other"], extra: 1 });
    const fails = await name({ url: `  ${there}/fails  `, events: ["rejected"] });
    const moved = await name({ url: `${there}/moved`, events: ["proposed"] });
    const gone = await name({ url: `${there}/gone`, events: ["published"] });
    const refused = await name({ url: nowhere, events: ["published"] });
    const written = await name({ url: " HTTP://A.test:80/a b?q=ç#part ", events: ["published"] });
    const listed = await ask("GET", "/api/webhooks", { cookie: owner });
    await ask("GET", "/health", { note: `the list shows a secret: ${[...secrets.values()].some((secret) => listed.text.includes(secret))}` });

    // The message that the wiki sends when the owner tests an address, and what it keeps.
    for (const id of [ok, fails, moved, gone, refused]) await ask("POST", `/api/webhooks/${id}/test`, { cookie: owner });
    await ask("POST", `/api/webhooks/${ok}/test`, { cookie: owner, raw: "not json" });
    for (const id of [999, "abc", "0", "1.5", "0x1", `%20${ok}`]) await ask("POST", `/api/webhooks/${id}/test`, { cookie: owner });
    await ask("GET", `/api/webhooks/${ok}/test`, { cookie: owner });
    await ask("GET", "/api/webhooks", { cookie: owner });
    const ids = new Map([[`${there}/ok`, ok], [`${there}/fails`, fails], [`${there}/moved`, moved], [`${there}/gone`, gone]]);
    const deliveries = new Set();
    for (const call of received) {
      const secret = secrets.get(ids.get(there + call.path)) ?? "";
      deliveries.add(call.headers["x-lonely-wiki-delivery"]);
      await ask("GET", "/health", {
        note: `received ${JSON.stringify({
          method: call.method, path: call.path, type: call.headers["content-type"], agent: call.headers["user-agent"], event: call.headers["x-lonely-wiki-event"],
          length: call.headers["content-length"] === String(Buffer.byteLength(call.body)),
          delivery: /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(call.headers["x-lonely-wiki-delivery"] ?? ""),
          signed: call.headers["x-lonely-wiki-signature"] === `sha256=${createHmac("sha256", secret).update(call.body).digest("hex")}`,
          body: call.body,
        })}`,
      });
    }
    await ask("GET", "/health", { note: `calls: ${received.length}, each with its own delivery: ${deliveries.size === received.length}` });

    // Forgetting an address.
    await ask("DELETE", `/api/webhooks/${written}`, { cookie: owner });
    await ask("DELETE", `/api/webhooks/${written}`, { cookie: owner });
    for (const id of ["abc", "0", "2147483648"]) await ask("DELETE", `/api/webhooks/${id}`, { cookie: owner });
    await ask("POST", `/api/webhooks/${written}/test`, { cookie: owner });
    await ask("GET", "/api/webhooks", { cookie: owner });

    // The wiki tells at most twenty addresses.
    for (let number = 0; number < 15; number++) await name({ url: `https://a.test/${number}`, events: ["published"] });
    await ask("POST", "/api/webhooks", { cookie: owner, body: { url: "https://a.test/21", events: ["published"] } });
  } finally {
    await new Promise((done) => other.close(done));
  }
}
