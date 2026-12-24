// An address written with escapes is the same address: Hono reads it after `decodeURI`, and
// the Rust server undoes the same escapes before it looks for the address.
export default async function addresses({ ask, ownerToken }) {
  const owner = (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie;
  await ask("GET", "/api/%61ccess", { cookie: owner });
  await ask("GET", "/api/%61ccess");
  await ask("POST", "/api/%73ession", { body: { token: "x" } });
  await ask("GET", "/%61pi/access", { cookie: owner });
  await ask("GET", "/%61pi/access");
  await ask("GET", "/api/access%2F", { cookie: owner });
  await ask("DELETE", "/api/access/%32", { cookie: owner });
  await ask("GET", "/health%20");
  await ask("GET", "/%68ealth");
}
