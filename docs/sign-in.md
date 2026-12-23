# Sign in

## The owner, the first time

When a new wiki starts it writes an address in its log: `Sign in as the owner: https://wiki.example.com/sign-in#…`. Open it, and the wiki asks for your email and a password. From then on you sign in with them, and that address stops working.

If you lose the password, start the server once with `--sign-in`. It forgets the password, ends your sessions and writes a new address, where you choose another one.

The sign-in page carries the name and the logo that the owner chose in **Settings**. Anyone who opens the address of the wiki sees those two, signed in or not, so choose a name and an image that may be public. Nothing else of the wiki is shown there.

## Everyone else

1.  In **Access**, give access to the person, with their email. The wiki shows an address once.
2.  Send it only to them. It signs in whoever opens it. When the wiki sends email, leave **Send the address to sign in to this email** checked and the wiki sends it for you.
3.  They choose a password, and the address stops working.

A password has at least 12 characters. A session lasts 30 days. Changing the password ends the sessions in other browsers.

## When someone forgets the password

What happens depends on whether the installation sends email (`SMTP_URL` and `MAIL_FROM`, in [the settings](../README.md#start-on-your-machine)).

*   **With email.** The sign-in page has **Forgot the password?**. The person writes their email and gets a message with an address that signs in once, within half an hour. After it they choose a new password. The old password works until the address is used, so asking for someone else changes nothing for them. The page answers the same for an email with access and for one without, and one email gets at most three such messages in a quarter of an hour.
*   **Without email.** **Reset the password** in **Access** ends their sessions and gives a new address, which the owner sends.

**Reset the password** also sends the new address by email when it can. If the message fails, the address is on the screen with the reason, and the owner sends it another way.

After ten wrong passwords for one email, the next tries wait until 15 minutes have passed since the first. Sessions that are open keep working.

## Without signing in

**Access**, **Visitors**, **Let anyone read it** makes the wiki public. A visitor reads the pages and the diagrams, searches and opens the graph, and sees who created each page and who changed it last. They do not see the closed folders, the history, the comments or the proposals, and they change nothing.

## With an identity provider

People can also sign in with the account they already have, at a provider of OpenID Connect such as Keycloak, Authentik, Google or Entra ID. Agents keep their tokens, and a password of the wiki keeps working.

### Set it up

1.  At the provider, register a web application with the redirect address `https://wiki.example.com/api/oidc/callback`.
2.  Start the wiki with the address of the provider and what it gave you:

    ```bash
    WIKI_URL=https://wiki.example.com \
    OIDC_ISSUER=https://id.example.com/realms/team \
    OIDC_CLIENT_ID=lonely-wiki \
    OIDC_CLIENT_SECRET=... pnpm start
    ```

3.  In **Access**, give each person the email they have at the provider, yours too. The first sign-in with that email ties the access to the identity. After it the email no longer matters.

### Let everyone of the provider in

`OIDC_ROLE=reader` gives that role to anyone the provider signs in and the owner did not name. It can also be `proposer` or `editor`. Use it only with a provider that holds nobody but your team: with Google it would let in anyone who has an account there.

### When it refuses

| What the screen says | What to do |
|---|---|
| The person has no access to this wiki | Give the email in **Access**, or set `OIDC_ROLE` |
| Check that the provider confirms your email | The provider did not say that the email is verified. Correct it there. Entra ID never says it: with a directory of your own, `OIDC_TRUST_EMAIL=1` accepts the email as it comes |
| The sign-in took too long, or started in another browser | Start again. It has ten minutes |
| The provider did not answer as expected | The reason is in the log of the wiki |

Revoking an access ends its sessions at the next request, and the same identity is refused until you give its email to a new access. A session lasts 30 days.

### How it works

The wiki uses the authorization code flow with PKCE, and checks the signature, the issuer, the audience, the time and the nonce of the answer. It asks for `openid email profile`, keeps the name, the email and the identifier of the person, and keeps no token of the provider.
