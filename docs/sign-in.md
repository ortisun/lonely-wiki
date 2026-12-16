# Sign in with an identity provider

People can sign in with the account they already have, at a provider of OpenID Connect such as Keycloak, Authentik, Google or Entra ID. Agents keep their tokens, and a token of a person keeps working.

## Set it up

1.  At the provider, register a web application with the redirect address `https://wiki.example.com/api/oidc/callback`.
2.  Start the wiki with the address of the provider and what it gave you:

    ```bash
    WIKI_URL=https://wiki.example.com \
    OIDC_ISSUER=https://id.example.com/realms/team \
    OIDC_CLIENT_ID=lonely-wiki \
    OIDC_CLIENT_SECRET=... pnpm start
    ```

3.  In **Access**, give each person the email they have at the provider, yours too. The first sign-in with that email ties the access to the identity. After it the email no longer matters.

## Let everyone of the provider in

`OIDC_ROLE=reader` gives that role to anyone the provider signs in and the owner did not name. It can also be `proposer` or `editor`. Use it only with a provider that holds nobody but your team: with Google it would let in anyone who has an account there.

## When it refuses

| What the screen says | What to do |
|---|---|
| The person has no access to this wiki | Give the email in **Access**, or set `OIDC_ROLE` |
| Check that the provider confirms your email | The provider did not say that the email is verified. Correct it there. Entra ID never says it: with a directory of your own, `OIDC_TRUST_EMAIL=1` accepts the email as it comes |
| The sign-in took too long, or started in another browser | Start again. It has ten minutes |
| The provider did not answer as expected | The reason is in the log of the wiki |

Revoking an access ends its sessions at the next request, and the same identity is refused until you give its email to a new access. A session lasts 30 days.

## How it works

The wiki uses the authorization code flow with PKCE, and checks the signature, the issuer, the audience, the time and the nonce of the answer. It asks for `openid email profile`, keeps the name, the email and the identifier of the person, and keeps no token of the provider.
