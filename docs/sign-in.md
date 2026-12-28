# Sign in

## The owner, the first time

When a new wiki starts it writes an address in its log: `Sign in as the owner: https://wiki.example.com/sign-in#…`. Open it, and the wiki asks for your email and a password. From then on you sign in with them, and that address stops working.

If you lose the password, or the phone with your [second factor](#a-second-factor), start the server once with `--sign-in`. It forgets the password, turns the second factor off, ends your sessions and writes a new address, where you choose another password.

The sign-in page carries the name and the logo that the owner chose in **Settings**. Anyone who opens the address of the wiki sees those two, signed in or not, so choose a name and an image that may be public. Nothing else of the wiki is shown there.

## Everyone else

1.  In **Access**, give access to the person, with their email. The wiki shows an address once.
2.  Send it only to them. It signs in whoever opens it. When the wiki sends email, leave **Send the address to sign in to this email** checked and the wiki sends it for you.
3.  They choose a password, and the address stops working.

A password has at least 12 characters. A session lasts 30 days. Changing the password ends the sessions in other browsers.

## When someone forgets the password

What happens depends on whether the installation sends email (`SMTP_URL` and `MAIL_FROM`, in [the settings](quick-start.md)).

*   **With email.** The sign-in page has **Forgot the password?**. The person writes their email and gets a message with an address that signs in once, within half an hour. After it they choose a new password. The old password works until the address is used, so asking for someone else changes nothing for them. The page answers the same for an email with access and for one without, and one email gets at most three such messages in a quarter of an hour.
*   **Without email.** **Reset the password** in **Access** ends their sessions and gives a new address, which the owner sends.
*   **With a second factor.** The address that came by email asks for the code before it opens anything, since reading the email of someone must not be enough. **Reset the password** asks for none: it turns the second factor off, because the owner vouches for the person.

**Reset the password** also sends the new address by email when it can. If the message fails, the address is on the screen with the reason, and the owner sends it another way.

After ten wrong passwords for one email, the next tries wait until 15 minutes have passed since the first. Sessions that are open keep working.

## A second factor

Someone who signs in with a password can ask the wiki for a second proof: a code of six digits that an authenticator app on their phone shows, and that changes every 30 seconds. Whoever learns the password does not get in without the phone. Any app that reads the usual QR code works, such as Aegis, Google Authenticator, Microsoft Authenticator, 2FAS or a password manager.

Each person turns on their own. It is for the password of the wiki: someone who signs in with an identity provider is asked no code here, since the provider has its own, and an agent uses a token.

### Turn it on

1.  Open **Your account**. Under the password, **Second factor** has **Turn on the second factor**.
2.  Type your current password. An open session is not enough to change how the account is protected.
3.  Scan the QR code with the app. If the app cannot scan, or is on the phone that shows the page, type or paste the key that is under the code. The app lists the wiki by its address, with your email.
4.  Type the code that the app shows, and press **Turn it on**. Nothing changes until that code is right, so an app that did not read the key locks nobody out. The key waits an hour for its code. After that, start again.
5.  The wiki shows 10 recovery codes, once. Keep them where you keep your passwords, and not only on the phone.

### Sign in

After the email and the password, the wiki asks for the code of the app. There is no session until the code is right, and the step waits five minutes: after that, start again with the email and the password.

A code works once. If you sign in twice within the same 30 seconds, wait for the app to show the next code. The wiki accepts the code of the 30 seconds before and after its own clock, so a phone that is a little late or early still works. A phone that is minutes off is refused: set its clock to the time of the network.

**Use a recovery code**, under the field, takes one of the 10 codes in place of the code of the app. Each one works once. It can be typed in small or capital letters, with or without the hyphens.

### New recovery codes, another phone, and turning it off

In **Your account**, **Second factor** says how many recovery codes are left.

*   **Make new recovery codes** asks for a code of the app, or a recovery code, and shows 10 new ones. The ones of before stop working.
*   **Turn off the second factor** asks for your current password and a code of the app, or a recovery code. From then on the password alone signs you in.
*   To move to another phone, turn it off and turn it on again with the new phone. A new key is made each time.

### When the phone is lost

| Who | What to do |
|---|---|
| You have a recovery code | Sign in with it, then turn the second factor off in **Your account** with your password and another recovery code, and turn it on again with the new phone |
| You have no recovery code | Ask the owner of the wiki for **Reset the password** in **Access**. It ends your sessions, forgets your password, turns your second factor off and gives you a new address to sign in, where you choose a password and turn the second factor on again |
| You are the owner | Start the server once with `--sign-in`, or beside a wiki that is running, `docker compose exec wiki wiki-pp --new-owner-address`. Either writes a new address in the log, and forgets your password and your second factor |

**Forgot the password?** on the sign-in page does not help here: the address it sends by email asks for the code too.

### For the owner

**Access** says **Second factor on** under the email of each person who turned it on. The wiki has no setting that asks it of everyone: you see who has it and ask the others.

**Reset the password** turns the second factor of that person off, and its button says so when the person has one.

### When it refuses

| What the screen says | What to do |
|---|---|
| This code is wrong | Type the six digits that the app shows now, for this wiki. If it keeps failing, the clock of the phone is off |
| This code was used already | Wait up to 30 seconds for the app to show the next one |
| The sign-in took too long | More than five minutes passed since the password. Start again with the email and the password |
| Too many wrong codes for this account | After ten wrong codes the next tries wait until 15 minutes have passed since the first, as with wrong passwords. Sessions that are open keep working |

### How it works

The codes are those of TOTP ([RFC 6238](https://www.rfc-editor.org/rfc/rfc6238)) with SHA-1, six digits and a step of 30 seconds, because that is what every authenticator app reads without being told. The QR code carries an address such as this one, drawn by the wiki itself, with nothing asked of another server:

```text
otpauth://totp/wiki.example.com:bia%40example.com?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=wiki.example.com&algorithm=SHA1&digits=6&period=30
```

The wiki keeps the recovery codes as fingerprints and cannot show them again. It keeps the key of the app as it is, since it needs the key to check a code: whoever reads the database of the wiki reads it ([the architecture](architecture.md#the-second-factor)).

## Without signing in

In **Administration → Features and AI**, set **Anonymous reading** to **On** to let anyone with the address read published pages, the feed and the sitemap. Choose **Off** to require sign-in. The setting is shared with **Access → Visitors** and takes effect on the next request.

Choose the default in **Features and AI** to follow `WIKI_ANONYMOUS_ENABLED`. The server accepts `1`, `true` or `on` for public reading, and `0`, `false` or `off` for private reading. The default is private. Restart the server or recreate the container after an environment change. A saved owner preference takes precedence, including a choice made before an upgrade.

A visitor reads the pages and the diagrams, searches and opens the graph, and sees who created each page and who changed it last. They do not see the closed folders, the history, the comments or the proposals, and they change nothing. Visitors cannot use chat. MCP clients still need a token. People can still sign in to use their usual permissions.

A public wiki is also read by programs, and by a browser without scripts:

*   **A search engine** reads each page that a visitor reads: its title, the start of its text as a description, its text and its links are in the HTML that the wiki sends. `/sitemap.xml` lists those pages with the day each one last changed, and `/robots.txt` names it and keeps crawlers out of the screens that are not documents.
*   **A reader of feeds** follows `/feed.xml`: the last 50 published changes, each with the documents it touched, who published it, when, and its message. So the name of an author and the message of a change are public too. Write a message that can be read by anyone.
*   **A closed folder is in none of them.** Its pages answer as a page that does not exist, and ask a search engine not to list them. A change that touches a closed folder and an open one shows only the open documents, without its message, which could tell what the closed page says.

A wiki that is not public tells every crawler to stay out, has no sitemap and no feed, and marks every page `noindex`. The server checks access on each request, even when a crawler ignores `robots.txt`.

When you make a public wiki private again, the wiki stops sending its pages at once. A search engine keeps what it copied until it reads the address again and finds `noindex`.

Every document prints, for a visitor too: **Print**, among the actions of a document, opens the print dialog of the browser, where "Save as PDF" makes the PDF ([what paper shows](design.md#on-paper)).

## Who reads and who changes a folder or a page

Everyone with access reads every folder, and whoever publishes does it anywhere. The owner changes that for a folder or for one page with a rule, in **Access**. The owner reads and changes everything, whatever the rules say.

### Make a group

A group saves naming the same people in each rule, and keeps the rules right when the team changes.

1.  Open **Access**. Under **Groups**, write the name of the group, such as `Payments team`.
2.  Check who is in it, people and agents, and choose **Create the group**. The table shows the group with its members.

**Change** brings the group back to the form, where you rename it or check other members. Whoever joins the group reads and changes what its rules say from that moment, and whoever leaves stops. **Remove** asks once more, with the name of the group on the button. The rules that named the group stay without it, so removing a group never opens anything.

### Close a folder or a page

1.  Under **Rules for folders and pages**, write the folder, such as `people/`, or the path of a page, such as `people/Salaries.md`. A page has to exist already.
2.  Keep **Only some read it**.
3.  Check the people, the agents and the groups that read it, and choose **Add the rule**.

For everyone else the folder or the page is as if it did not exist: it is not in the list of documents, in the search, in the graph, in the history or in a notice, and a link to it looks like a link to a page that nobody wrote. A visitor never reads it. The rule of a page goes with the page when someone moves or renames it.

### Let only some change a folder or a page

1.  Write the folder or the page as above, and choose **Everyone reads it, and only some change it**.
2.  Check who changes it, and choose **Add the rule**.

Everyone still reads it. The page says **Only some people change this** beside its author. Someone whom the rule does not name, an editor too, gets **Propose** in place of **Publish** there, and the proposal is decided by one of the people of the rule. This covers editing, moving in or out, deleting and restoring an old version.

A rule gives nobody more than their role: a person who only proposes still proposes in a folder whose rule names them, and a reader still only reads.

### What a rule looks like to the others

| Who | In a closed folder or page | Where only some change |
|---|---|---|
| The owner | Reads and changes | Reads and changes |
| Someone the rule names, or in a group that it names | Reads, and changes as their role allows | Reads, and changes as their role allows |
| Anyone else with access | Does not see that it exists | Reads, and proposes if their role allows |
| A visitor | Does not see that it exists | Reads |

A path has one rule. To have a folder that only some read and where fewer still publish, close the folder and add a second rule for a folder inside it or for its pages. **Change** brings a rule back to the form, and **Remove the rule** opens the folder or the page to everyone again.

### When it refuses

| What the wiki says | What to do |
|---|---|
| `The wiki has no document ...` | A rule for a page needs a page that exists. Check the path, or write a folder |
| `Only some people change ... Propose the change instead.` | Choose **Propose**. One of the people of the rule decides |
| `Only some people change ... One of them decides.` | You opened a proposal that touches such a page. Leave it to one of them, or ask the owner to add you to the rule |
| `Another group is named ...` | Two groups cannot have the same name, whatever the capital letters |

## With an identity provider

[Hodor](https://ortisun.github.io/hodor/) is the default identity provider. The wiki trusts a tenant only after you configure its issuer. Without an issuer the local owner can still start the wiki. Existing installations that set only the OIDC variables keep using that provider. Select one provider per installation. Changing the profile requires a restart. Passwords, recovery and agent tokens remain available.

### [Hodor](https://ortisun.github.io/hodor/)

1.  Register a web client named `lonely-wiki` in your tenant. Allow the exact callback `https://wiki.example.com/api/oidc/callback`, authorization code with PKCE and the scopes `openid email profile`.
2.  Set the public wiki address and the tenant issuer. A public client needs no secret. For a confidential client supply `HODOR_CLIENT_SECRET` through the process environment. Set `HODOR_CLIENT_ID` to the client identifier returned by [Hodor](https://ortisun.github.io/hodor/). Its generated identifier may differ from the display name. The default is `wiki++`.

    ```bash
    WIKI_URL=https://wiki.example.com \
    HODOR_URL=https://login.example.com HODOR_TENANT=team \
    HODOR_CLIENT_ID=your-client-id pnpm start
    ```

3.  In **Access**, give each person the email the provider confirms, yours too. Choose **Sign in with [Hodor](https://ortisun.github.io/hodor/)**. The first sign-in binds the account to its issuer and subject. A later email change at the provider does not transfer access. Moving to a new issuer requires reviewing those bindings in **Access**.

The wiki requests `email`, `email_verified` and `name` in the signed ID token. Confirm the person’s email in [Hodor](https://ortisun.github.io/hodor/) before the first sign-in.

`HODOR_ISSUER` can name the complete address instead of the two parts. For a local [Hodor](https://ortisun.github.io/hodor/) installation with tenant `t-01`, the issuer is `http://localhost:21080/t/t-01`. Use HTTPS outside loopback. Both the browser and the wiki must reach the issuer. Inside a container, localhost is the container itself.

### SAML 2.0 and LDAP

[Hodor](https://ortisun.github.io/hodor/) can connect the wiki to an external SAML 2.0 identity provider or LDAP directory. The browser signs in through [Hodor](https://ortisun.github.io/hodor/). [Hodor](https://ortisun.github.io/hodor/) validates the assertion or checks the directory password and issues a signed OpenID Connect token to the wiki. The wiki never needs a directory password, a bind secret or a SAML signing key.

[Hodor](https://ortisun.github.io/hodor/) 0.7.0 [lists an external review of SAML as pending](https://github.com/ortisun/hodor/blob/832649d4d43ca0c9ea9ec52e6e5f5a6be35a9c99/README.md). Check the status of your version before using SAML for real accounts.

1.  Create a dedicated [Hodor](https://ortisun.github.io/hodor/) application and client as above. Keep the application ID for routing and the client ID for the wiki. Register the callback on the wiki origin.
2.  On the [Hodor](https://ortisun.github.io/hodor/) administration host, add the connector to the same tenant. Use the [Hodor provider guide](https://ortisun.github.io/hodor/examples/signing-in-through-identity-providers/) and the settings below. [Hodor](https://ortisun.github.io/hodor/) administration credentials belong on that host alone.
3.  Check that the alias belongs to the right connector. Review existing [routing rules](https://ortisun.github.io/hodor/guide/tenants/route-people-to-their-provider/) and their priority. Run the helper once to add an application rule. It offers only the named provider for this application. For LDAP substitute `ldap` and `wiki-directory`.

    ```sh
    IAM_PROVIDER=saml2 HODOR_TENANT=team HODOR_APPLICATION_ID=your-application-id \
      HODOR_PROVIDER_ALIAS=wiki-saml ./deploy/hodor-route.sh
    ```

4.  Set the following variables on the wiki and restart it. Use `IAM_PROVIDER=ldap` for a directory. The profile controls the sign-in button and the checks in the wiki. [Hodor](https://ortisun.github.io/hodor/) controls which upstream can sign in. A profile alone cannot enforce routing at the issuer.

    ```sh
    WIKI_URL=https://wiki.example.com
    IAM_PROVIDER=saml2
    HODOR_ISSUER=https://login.example.com/t/team
    HODOR_CLIENT_ID=your-client-id
    ```

5.  Test in a private window with a reader who has a confirmed address in **Access**. Check the provider shown, the returned account and its permissions. Both profiles ignore `OIDC_TRUST_EMAIL`. Before the first binding, [Hodor](https://ortisun.github.io/hodor/) must confirm the address. Only let a connector vouch for email if it verifies the address and users cannot replace it with someone else's.

To offer several connectors on one sign-in screen, keep the default `hodor` profile and configure the choice in [Hodor](https://ortisun.github.io/hodor/). For domain routing, optionally set `HODOR_DOMAIN_HINT=example.com` to a domain verified by the tenant. The hint helps route the browser. Access rules still apply.

#### Connect a SAML identity provider

Obtain the entity ID, HTTPS sign-on address and current public signing certificate directly from the administrator of the provider. Configure [Hodor](https://ortisun.github.io/hodor/) with the public address browsers reach. For example, run this on the [Hodor](https://ortisun.github.io/hodor/) host.

```sh
hodor-cli provider add --tenant team --alias wiki-saml --kind saml \
  --name "Company sign-in" --issuer "$SAML_ENTITY_ID" \
  --sign-on-address "$SAML_SSO_URL" --certificate "$(cat "$SAML_CERTIFICATE_FILE")"
```

Give the provider the metadata address printed by [Hodor](https://ortisun.github.io/hodor/). It ends in `/t/team/interaction/sign-in/providers/wiki-saml/saml/metadata`. Require signed responses and a stable identifier. Coordinate certificate rotation with the provider.

#### Connect an LDAP directory

Allow the exact directory host and port in [Hodor](https://ortisun.github.io/hodor/)'s `HODOR_DIRECTORY_HOSTS`. Use LDAPS with a trusted certificate. Give a read-only bind account access to the required subtree and supply its password to the [Hodor](https://ortisun.github.io/hodor/) CLI as `HODOR_PROVIDER_CLIENT_SECRET` from a secret store. Adapt the search base and unique login attribute to the directory.

```sh
hodor-cli provider add --tenant team --alias wiki-directory --kind ldap \
  --name "Company directory" --issuer ldaps://directory.example.com:636 \
  --client-id "$LDAP_BIND_DN" --base "ou=people,dc=example,dc=com" \
  --filter '(uid={identifier})'
```

### Other providers

| IAM_PROVIDER | Configure | Browser sign-in |
|---|---|---|
| `hodor` (default) | `HODOR_ISSUER` or `HODOR_URL` and `HODOR_TENANT` | [Hodor](https://ortisun.github.io/hodor/) at `/t/<tenant>` |
| `saml2` or `ldap` | [Hodor](https://ortisun.github.io/hodor/) issuer and dedicated `HODOR_CLIENT_ID` | [SAML 2.0 or LDAP](#saml-20-and-ldap) |
| `keycloak` | `KEYCLOAK_ISSUER` or `KEYCLOAK_URL` and `KEYCLOAK_REALM`. Optional `KEYCLOAK_CLIENT_ID` and `KEYCLOAK_CLIENT_SECRET` | The [realm](https://www.keycloak.org/securing-apps/oidc-layers) at `/realms/<realm>` with the same callback and default client name |
| `oidc` | `OIDC_ISSUER`, `OIDC_CLIENT_ID` and optionally `OIDC_CLIENT_SECRET` | OpenID Connect discovery, including Authentik and Entra ID |
| `firebase` | `FIREBASE_PROJECT_ID` and optionally `FIREBASE_API_KEY` | A Firebase ID token or, when the API key is set, the project's email and password sign-in |
| `local` | No external credentials | Accounts of the wiki alone |

For Firebase, an application can send a fresh ID token as `{"id_token":"…"}` to `POST /api/session/firebase` with JSON from the wiki. With the key configured, the form sends credentials to the wiki over HTTPS and the server uses Firebase's [password endpoint](https://firebase.google.com/docs/reference/rest/auth#section-sign-in-email-password). The wiki [verifies the returned ID token](https://firebase.google.com/docs/auth/admin/verify-id-tokens) against the project and Google's signing keys before issuing a session. A custom token, a refresh token or a project key cannot replace an ID token. Use the token flow for sign-in methods that require additional steps. Firebase must confirm the email for a first binding.

### Require a group at sign-in

Set `IAM_REQUIRED_CLAIM=/groups` and `IAM_REQUIRED_VALUE=wiki-users` to require that exact string in a signed identity claim, either as the whole string or one item of an array. A nested claim uses a JSON pointer, for example `/realm_access/roles` when Keycloak includes those roles in the ID token. This check runs at external sign-in. It does not revoke existing wiki sessions or change the local password policy. Revoke the person's access in the wiki for an immediate block.

### Authorize API requests separately

Set `IAM_API_AUDIENCE` to the API resource identifier, different from the browser client ID. The wiki verifies a signed JWT access token sent as `Authorization: Bearer …` against the configured issuer and its published keys. It accepts only an already linked, active person and never issues a session for this token. For a server that does not advertise its keys through OpenID discovery, set `IAM_API_JWKS_URI` to its trusted HTTPS key set.

By default the authorization server is the sign-in issuer. For a separate service set `IAM_API_ISSUER` and `IAM_API_SUBJECT_CLAIM`, for example `/wiki_subject`. The service must supply this immutable claim itself. It must equal the user's subject at the sign-in issuer. Never map a user-editable display name or email. Use the issuer's exact spelling.

| Scope | Content routes |
|---|---|
| `wiki.read` | GET for me, document, documents, graph, search, changes, history, story, revisions, raw and rendered content |
| `wiki.write` | POST to `/api/check` and `/api/changes`. The person's own publishing and review rules still apply |

Override the two scope names separately with `IAM_API_READ_SCOPE` and `IAM_API_WRITE_SCOPE`. Each is an exact word in the token's space-separated `scope`. The scopes never grant administrative or account operations. A token with both scopes can read and submit. An unverified token gives 401. Missing authority or a missing link gives 403. The integration accepts signed JWTs, not opaque reference tokens. Revocation at the provider alone takes effect when the JWT expires. Keep its lifetime short.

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

With an OpenID Connect provider the wiki uses the authorization code flow with PKCE, and checks the signature, the issuer, the audience, the time and the nonce of the answer. It asks for `openid email profile`, keeps the name, the email and the identifier of the person, and keeps no token of the provider.
