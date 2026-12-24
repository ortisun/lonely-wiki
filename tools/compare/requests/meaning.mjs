// The search by meaning, at `GET /api/close`: both servers start with a model, which is a
// server that this file starts on this machine. It knows three subjects and answers as the
// services do. A change that is published is read beside the request, so this file waits,
// outside `ask`, until the model was asked about it, and then asks the wiki.
//
// Without a model the address answers an empty list: tools/compare/requests/wiki.mjs has no
// model, and asks it there.
import { createServer } from "node:http";

const SUBJECTS = [/money|payment|refund|cash/gi, /cat|dog|animal|pet/gi, /rain|sun|weather/gi];
let asked = 0;
const model = createServer(async (request, response) => {
  let body = "";
  for await (const piece of request) body += piece;
  const { input } = JSON.parse(body);
  asked += 1;
  const data = input.map((text, index) => ({ index, embedding: [...SUBJECTS.map((one) => (text.match(one) ?? []).length), 0.1] }));
  response.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify({ data: data.reverse() }));
});
await new Promise((done) => model.listen(0, "127.0.0.1", done));
model.unref();

export const env = { EMBEDDINGS_URL: `http://127.0.0.1:${model.address().port}/v1/`, EMBEDDINGS_MODEL: "m", EMBEDDINGS_KEY: "k" };

export default async function meaning({ ask, ownerToken }) {
  const owner = { cookie: (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie };
  const made = await ask("POST", "/api/access", { ...owner, body: { name: "Rui", kind: "person", role: "reader" } });
  const rui = { headers: { authorization: `Bearer ${made.json.token}` } };
  /** Publishes, and waits until the model was asked about each document that changed. */
  const publish = async (documents, ...edits) => {
    const before = asked;
    await ask("POST", "/api/changes", { ...owner, body: { message: "x", publish: true, edits } });
    for (let tries = 0; asked < before + documents && tries < 400; tries += 1) await new Promise((done) => setTimeout(done, 25));
    await new Promise((done) => setTimeout(done, 300));
  };
  const write = (path, content, base_revision) => ({ action: "write", path, content, base_revision });

  await ask("GET", "/api/close?q=payment", owner);
  await publish(4, write("a.md", "# Refunds\n\nThe cash goes back."), write("b.md", "# Dogs\n\nA pet."), write("staff/Pay.md", "# Pay\n\nThe money of each person."), write("c.md", "# Weather\n\nRain, and then the sun.\n\nA cat in the rain."), write("pictures/empty.md", ""));
  for (const q of ["payment", "animal", "rain", "nothing of the three", "", "PAYMENT refund cash", "a cat and its money"]) {
    await ask("GET", `/api/close?q=${encodeURIComponent(q)}`, owner);
    await ask("GET", `/api/close?q=${encodeURIComponent(q)}`, rui);
  }
  await ask("GET", "/api/close", owner);
  await ask("GET", "/api/close?q=payment&q=animal", owner);
  await ask("GET", "/api/close?q=payment");
  await ask("POST", "/api/close?q=payment", owner);
  await ask("POST", "/api/closed", { ...owner, body: { folder: "staff", readers: [] } });
  await ask("GET", "/api/close?q=payment", owner);
  await ask("GET", "/api/close?q=payment", rui);
  const b = (await ask("GET", "/api/history?path=b.md", owner)).json[0].id;
  await publish(1, write("b.md", "# Sun\n\nThe weather.", b));
  await ask("GET", "/api/close?q=rain", rui);
  await publish(0, { action: "delete", path: "b.md", base_revision: (await ask("GET", "/api/history?path=b.md", owner)).json[0].id });
  await ask("GET", "/api/close?q=rain", rui);
  await ask("POST", "/api/visitors", { ...owner, body: { on: true } });
  await ask("GET", "/api/close?q=payment");
}
