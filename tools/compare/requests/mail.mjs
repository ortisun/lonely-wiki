// The requests about the email: the address of a new person, a new address for one who has
// access, and an address for who forgot the password. Both servers start with the same
// `SMTP_URL`, which names a small server of email that this file is: it listens on this
// machine, speaks SMTP without TLS, takes one user and one password, and keeps every message.
// What arrived is compared too: it is written in the line of the request that follows, as the
// `note` of that request, with whom the message is from and to, its subject and its text read
// back from their encodings, and how the server signed in.
//
// What is not asked: a message that fails. The answer then holds the words of the failure,
// which `nodemailer` and the Rust server write each in their own way (docs/server-in-rust.md,
// "Where the two servers differ today"). And what gathered for who follows a document, which
// needs `wiki` to publish a change.
import { createServer } from "node:net";

const user = "wiki@example.com";
const password = "p@ss word/+of:the wiki";
const messages = [];

const sink = createServer((socket) => {
  const heard = { lines: [], signedIn: null };
  let data = false;
  let buffer = "";
  socket.setEncoding("latin1");
  socket.write("220 sink.test ESMTP\r\n");
  socket.on("data", (chunk) => {
    buffer += chunk;
    for (;;) {
      if (data) {
        const end = buffer.indexOf("\r\n.\r\n");
        if (end < 0) return;
        // A line that starts with a dot comes with one more.
        messages.push({ ...heard, raw: buffer.slice(0, end + 2).replace(/^\./gm, "") });
        buffer = buffer.slice(end + 5);
        data = false;
        socket.write("250 2.0.0 kept\r\n");
        continue;
      }
      const end = buffer.indexOf("\r\n");
      if (end < 0) return;
      const line = buffer.slice(0, end);
      buffer = buffer.slice(end + 2);
      const verb = line.split(/[ :]/)[0].toUpperCase();
      if (verb === "EHLO") socket.write("250-sink.test\r\n250 AUTH PLAIN LOGIN\r\n");
      else if (verb === "AUTH") {
        heard.signedIn = Buffer.from(line.split(" ")[2] ?? "", "base64").toString() === `\0${user}\0${password}`;
        socket.write(heard.signedIn ? "235 2.7.0 ok\r\n" : "535 5.7.8 no\r\n");
      } else if (verb === "DATA") {
        data = true;
        socket.write("354 go\r\n");
      } else if (verb === "QUIT") {
        socket.write("221 bye\r\n");
        socket.end();
      } else {
        if (verb === "MAIL" || verb === "RCPT") heard.lines.push(line);
        socket.write("250 ok\r\n");
      }
    }
  });
  socket.on("error", () => {});
});
await new Promise((done) => sink.listen(0, "127.0.0.1", done));
sink.unref();

export const env = {
  SMTP_URL: `smtp://${encodeURIComponent(user)}:${encodeURIComponent(password)}@127.0.0.1:${sink.address().port}`,
  MAIL_FROM: "The wiki <wiki@example.com>",
};

const quoted = (text) => Buffer.from(text.replace(/=\r\n/g, "").replace(/=([0-9A-F]{2})/gi, (_, hex) => String.fromCharCode(parseInt(hex, 16))), "latin1");

/** A header with the words that RFC 2047 encodes read back. */
const words = (value) =>
  value
    .replace(/(\?=)\s+(=\?)/g, "$1$2")
    .replace(/=\?utf-8\?([bq])\?([^?]*)\?=/gi, (_, how, word) => (how.toLowerCase() === "b" ? Buffer.from(word, "base64") : quoted(word.replace(/_/g, " "))).toString("utf8"));

/** A message as a person would read it, on one line. */
function read({ raw, lines, signedIn }) {
  const at = raw.indexOf("\r\n\r\n");
  const headers = new Map(raw.slice(0, at).replace(/\r\n[ \t]+/g, " ").split("\r\n").map((line) => [line.slice(0, line.indexOf(":")).toLowerCase(), line.slice(line.indexOf(":") + 1).trim()]));
  const body = raw.slice(at + 4);
  const encoding = headers.get("content-transfer-encoding") ?? "7bit";
  const bytes = encoding === "base64" ? Buffer.from(body, "base64") : encoding === "quoted-printable" ? quoted(body) : Buffer.from(body, "latin1");
  return JSON.stringify({
    envelope: lines, signedIn, from: words(headers.get("from")), to: words(headers.get("to")), subject: words(headers.get("subject")),
    type: headers.get("content-type"), mime: headers.get("mime-version"), id: /^<[0-9a-f-]{36}@example\.com>$/.test(headers.get("message-id")), date: / \+0000$/.test(headers.get("date")),
    text: bytes.toString("utf8").replace(/\r\n/g, "\n"),
  });
}

export default async function mail({ ask, ownerToken }) {
  const start = messages.length;
  const arrived = () => messages.slice(start);
  /** What arrived since the last time, to write in the line of the next request. */
  let seen = 0;
  const note = () => {
    const now = arrived().slice(seen).map(read);
    seen += now.length;
    return `arrived: [${now.join(", ")}]`;
  };
  const token = (place) => /sign-in#(lw_\S+)/.exec(JSON.parse(read(arrived().at(place))).text)?.[1];
  const owner = (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie;
  const access = (body) => ask("POST", "/api/access", { cookie: owner, body });

  // The address of a new person, which signs in.
  const bia = await access({ name: "Bia Reis", kind: "person", role: "editor", email: "Bia@x.test", send: true });
  const first = await ask("POST", "/api/session", { body: { token: token(-1) }, note: note() });
  await ask("POST", "/api/account", { cookie: first.cookie, body: { password: "correct horse battery" } });
  // Someone with no email, and an agent, are sent nothing, and the answer says that it was sent.
  const rui = await access({ name: "Rui", kind: "person", role: "reader", send: true });
  await access({ name: "bot", kind: "agent", role: "proposer", send: true });
  await access({ name: "Caio Sá", kind: "person", role: "reader", email: "caio@x.test", send: false });
  await access({ name: "Davi", kind: "person", role: "reader", email: "davi@x.test" });
  await ask("GET", "/health", { note: note() });

  // A new address for someone who has access, in the language of the person.
  const again = await ask("POST", "/api/session", { body: { email: "bia@x.test", password: "correct horse battery" } });
  await ask("POST", "/api/account/language", { cookie: again.cookie, body: { language: "pt" } });
  await ask("POST", `/api/access/${bia.json.principal.id}/renew`, { cookie: owner, body: { send: true } });
  await ask("POST", "/api/session", { body: { token: token(-1) }, note: note() });
  await ask("POST", `/api/access/${rui.json.principal.id}/renew`, { cookie: owner, body: { send: true } });
  await ask("POST", `/api/access/${bia.json.principal.id}/renew`, { cookie: owner });
  await ask("POST", "/api/access/999/renew", { cookie: owner, body: { send: true } });
  await ask("GET", "/health", { note: note() });

  // An address for who forgot the password.
  for (const body of [{}, { email: 5 }, { email: null }, { email: "a".repeat(255) }, null, "bia@x.test", ["bia@x.test"]]) await ask("POST", "/api/forgot", { body });
  await ask("POST", "/api/forgot", { raw: "{not json" });
  await ask("POST", "/api/forgot", { raw: "" });
  await ask("POST", "/api/forgot", { headers: { "content-type": "text/plain" }, body: { email: "bia@x.test" } });
  await ask("GET", "/api/forgot");
  await ask("GET", "/api/forgot", { cookie: owner });
  await ask("POST", "/api/forgot", { headers: { origin: "http://evil.test" }, body: { email: "bia@x.test" } });
  for (const email of ["nobody@x.test", "", "bot", "not an email", "Rui", "a".repeat(254)]) await ask("POST", "/api/forgot", { body: { email } });
  await ask("GET", "/health", { note: note() });
  await ask("POST", "/api/forgot", { body: { email: "  BIA@x.test " } });
  // The address signs in once, and the password is forgotten.
  const forgotten = token(-1);
  const inside = await ask("POST", "/api/session", { body: { token: forgotten }, note: note() });
  await ask("POST", "/api/session", { body: { token: forgotten } });
  await ask("POST", "/api/session", { body: { email: "bia@x.test", password: "correct horse battery" } });
  await ask("GET", "/api/people", { cookie: again.cookie });
  await ask("GET", "/api/people", { cookie: inside.cookie });
  await ask("POST", "/api/forgot", { cookie: inside.cookie, body: { email: "caio@x.test", extra: true } });
  await ask("GET", "/health", { note: note() });
  // No more than three in a quarter of an hour for one email.
  for (let turn = 0; turn < 5; turn++) await ask("POST", "/api/forgot", { body: { email: "davi@x.test" } });
  await ask("GET", "/health", { note: note() });
  // Someone whose access ended is sent nothing.
  await ask("DELETE", `/api/access/${bia.json.principal.id}`, { cookie: owner });
  await ask("POST", "/api/forgot", { body: { email: "bia@x.test" } });
  await ask("GET", "/health", { note: note() });
}
