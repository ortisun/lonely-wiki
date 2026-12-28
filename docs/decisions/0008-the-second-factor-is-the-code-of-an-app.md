# 8. The second factor is the code of an authenticator app

Accepted on 2026-12-23. The owner asked that someone who signs in with a password be able to add a second factor.

**Before.** A password alone opened the wiki. scrypt and the brake made it slow to guess, and nothing stopped someone who had learned it.

**Now.** A person ties an authenticator app to their account, and the sign-in asks for its code after the password.

*   The codes are TOTP, as in RFC 6238, with SHA-1, six digits and 30 seconds. Every authenticator app reads these values, and some ignore any other. The wiki makes them with `node:crypto` and no library.
*   The password gives a ticket of five minutes, and only the code turns it into a session. The ticket is in a table of its own and answers to one address.
*   Ten recovery codes, each used once, are for a lost phone. The owner can also reset the password, which turns the factor off, and the command that gives the owner a new address does the same for the owner.
*   The address for a forgotten password asks for the code too. Otherwise the email of a person would be worth as much as the password and the phone together.
*   Signing in with an identity provider asks no code. The provider has its own second factor, and asking twice would teach people to turn one of them off.

**What it costs.** The key of the app is in the database as it is, because the server computes the code from it. Whoever reads the database, or a copy of it, can make the codes of everyone: the second factor protects against a password that leaked, not against a database that did. The recovery codes and the tickets are fingerprints. SHA-1 is kept because the apps ask for it; inside HMAC it has no known weakness that matters here. A code of six digits is only as strong as the brake on guessing it, which is in the memory of the server.

**What was left out.** Passkeys and security keys (WebAuthn) resist a false sign-in page, which a typed code does not. They were left out because they need HTTPS and a fixed name, which a wiki on a machine or a private network does not always have, and a library to check them on the server. A code by email or by SMS was left out: the first is worth no more than the email that already resets the password, and the second needs a service that sends it. A setting that asks the second factor of everyone was left out for now: the owner sees who has it on. Keeping the key encrypted with a secret of the installation was left out: the secret would sit beside the database on most installations.
