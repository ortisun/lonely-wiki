# Webhooks

A webhook is an address of another program that the wiki tells when something happens. A chat announces the change, a site is built again, a search of your own indexes the page. This page says how to name one, what the wiki sends, and how the other program checks that a message is true.

## Name an address

Only the owner does it.

1.  Open **Access** and go to **Webhooks**.
2.  Write the address of the other program, such as `https://chat.example.com/hooks/wiki`. It starts with `https://` or `http://` and carries no name and no password.
3.  Choose when it is told, and press **Add the address**.
4.  Copy the secret. The wiki shows it once. The other program keeps it to check each message.
5.  Press **Test**. The wiki sends a message with the event `ping`, and the row shows what the address answered.

The wiki tells at most 20 addresses. If two requests try to add the last address at the same time, one succeeds and the other receives HTTP 409.

## The events

| Event | When | What the message has |
|---|---|---|
| `published` | A change is published, by its author or by whoever approved a proposal | `change`, `documents` |
| `proposed` | A change waits for a review | `change`, `documents` |
| `rejected` | A proposal is refused | `change`, with `decided_by` and, when the reviewer wrote one, `note`; `documents` |
| `comment` | Someone comments on a document | `comment`, and `documents` with the one document |
| `ping` | The owner presses **Test** | Nothing more |

## The message

The wiki sends a `POST` with a body in JSON.

| Header | What it holds |
|---|---|
| `Content-Type` | `application/json` |
| `User-Agent` | `wiki++` |
| `X-Lonely-Wiki-Event` | The event, as in the body |
| `X-Lonely-Wiki-Delivery` | An identifier of the message. Each new try of the same message carries the same one, so the other program can do nothing the second time |
| `X-Lonely-Wiki-Signature` | `sha256=` and the HMAC-SHA256 of the body with the secret, in hexadecimal |

This is the body of a change that wrote two pages, as the wiki sent it in a test:

```json
{
  "event": "published",
  "at": "2026-12-23T21:09:22.741Z",
  "wiki": "http://127.0.0.1:4791",
  "change": {
    "id": 3,
    "message": "Say who keeps this wiki",
    "author": "owner",
    "url": "http://127.0.0.1:4791/changes/3"
  },
  "documents": [
    {
      "path": "Home.md",
      "title": "Card payments",
      "action": "write",
      "url": "http://127.0.0.1:4791/w/Home.md"
    },
    {
      "path": "team/Who we are.md",
      "title": "Who we are",
      "action": "write",
      "url": "http://127.0.0.1:4791/w/team/Who%20we%20are.md"
    }
  ]
}
```

And the body of a comment:

```json
{"event":"comment","at":"2026-12-23T21:09:22.745Z","wiki":"http://127.0.0.1:4791","comment":{"id":1,"author":"owner","text":"Should this name the team lead?"},"documents":[{"path":"Home.md","title":"Card payments","url":"http://127.0.0.1:4791/w/Home.md"}]}
```

| Field | What it is |
|---|---|
| `event` | One of the events above |
| `at` | When the wiki wrote the message |
| `wiki` | The address of the wiki, as `WIKI_URL` gives it |
| `change.id`, `change.url` | The change, and its page in the wiki |
| `change.message` | What the author wrote about the change. `null` when the change also touches a closed folder, since the message may speak of it |
| `change.author` | The name of who wrote the change, a person or an agent |
| `change.decided_by` | Who published or refused it, when that is not the author |
| `change.note` | What the reviewer wrote when refusing |
| `documents[].path`, `.url` | The document, and its page in the wiki |
| `documents[].title` | Its title. A proposal has none, since it is not published |
| `documents[].action` | `write` or `delete` |
| `comment.id`, `.author`, `.text` | The comment, with its whole text |

## What a message never has

*   **The content of a document.** The other program asks the wiki for it, with an access of its own, and gets only what that access reads.
*   **Anything of a closed folder.** A document in a closed folder is left out of `documents`, and a change or a comment that touches only closed folders sends no message. An address outside is nobody's reader.

## Check the signature

Anyone who learns the address could send it a false message. The signature says that the message came from this wiki: compute the HMAC-SHA256 of the body, exactly as it arrived, with the secret, and compare it with the header in constant time.

This receiver, in Node, prints who changed what and refuses anything not signed:

```js
import { createHmac, timingSafeEqual } from "node:crypto";
import { createServer } from "node:http";

const secret = process.env.WIKI_WEBHOOK_SECRET;

createServer((request, response) => {
  const chunks = [];
  request.on("data", (chunk) => chunks.push(chunk));
  request.on("end", () => {
    const body = Buffer.concat(chunks);
    const expected = `sha256=${createHmac("sha256", secret).update(body).digest("hex")}`;
    const given = String(request.headers["x-lonely-wiki-signature"] ?? "");
    if (given.length !== expected.length || !timingSafeEqual(Buffer.from(given), Buffer.from(expected))) {
      response.writeHead(401).end();
      return;
    }
    const message = JSON.parse(body.toString("utf8"));
    if (message.event === "published") {
      console.log(`${message.change.author}: ${message.change.message}`);
      for (const document of message.documents) console.log(`  ${document.action} ${document.url}`);
    }
    response.writeHead(204).end();
  });
}).listen(8787, "127.0.0.1");
```

Started with the secret in `WIKI_WEBHOOK_SECRET`, named as a webhook of a test wiki, and after one change of two pages, it printed:

```
owner: Say what the issuer checks
  write http://127.0.0.1:4791/w/concepts/Issuer.md
  write http://127.0.0.1:4791/w/concepts/Chargeback.md
```

A message sent to it with a wrong signature got `401`.

## When the other program fails

An answer from 200 to 299 is a success. Anything else, no answer in 10 seconds, or an answer that sends the wiki to another address, is a failure. The wiki then tries again after 5 seconds and after 60 seconds more, and stops. **Access** shows what the address answered last, or why it could not be reached.

*   The tries are kept in memory: a wiki that stops between two of them does not make the rest.
*   A message that failed three times is not sent later. A program that must miss nothing reads `Recent changes` through an access of its own.
*   The wiki follows no redirect, so the address the owner named is the only one that hears.
*   Saving a change never waits for a webhook, and a webhook that fails never undoes one.

## How it is built

`crates/server/src/webhooks.rs` holds the addresses and sends the messages. `wiki` tells it after a change is saved, and `comments` after a comment, through the two functions of `events.rs` that also write [the notices](architecture.md#who-is-told). At most eight messages are on their way to one address at once, and the others wait. The secret is kept as it is in the database, since the wiki needs it to sign: whoever reads the database reads it.
