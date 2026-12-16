// Sign-in with an identity provider, by OpenID Connect: the authorization code flow with PKCE.
// The provider says who someone is. The wiki says what they may do, in Access, as before.
import { createHash, randomBytes } from "node:crypto";
import { createRemoteJWKSet, jwtVerify } from "jose";

import { WikiError } from "./errors.ts";
import type { Principals, Role } from "./principals.ts";

export interface OidcOptions {
  issuer: string;
  clientId: string;
  clientSecret?: string | undefined;
  /** The address of the wiki as a browser opens it, without a last slash. */
  wiki: string;
  /** The role of a person the owner did not name. Without it they are refused. */
  role?: Exclude<Role, "owner"> | undefined;
  /** For a provider that gives no `email_verified`, and whose addresses the owner trusts. */
  trustEmail?: boolean;
}

interface Provider {
  issuer: string;
  authorization_endpoint: string;
  token_endpoint: string;
  jwks_uri: string;
  token_endpoint_auth_methods_supported?: string[];
  keys: ReturnType<typeof createRemoteJWKSet>;
}

const random = (): string => randomBytes(32).toString("base64url");

export class Oidc {
  private readonly options: OidcOptions;
  private readonly principals: Principals;
  private found: Provider | null = null;

  constructor(principals: Principals, options: OidcOptions) {
    this.principals = principals;
    this.options = options;
  }

  private get callback(): string {
    return `${this.options.wiki}/api/oidc/callback`;
  }

  /** Where to send the browser, and what it keeps until it returns. */
  async start(): Promise<{ address: string; kept: string }> {
    const provider = await this.provider();
    const [state, nonce, verifier] = [random(), random(), random()];
    const address = new URL(provider.authorization_endpoint);
    for (const [name, value] of Object.entries({
      response_type: "code", client_id: this.options.clientId, redirect_uri: this.callback, scope: "openid email profile",
      state, nonce, code_challenge: createHash("sha256").update(verifier).digest("base64url"), code_challenge_method: "S256",
    })) address.searchParams.set(name, value);
    return { address: address.href, kept: `${state}.${nonce}.${verifier}` };
  }

  /** The token of a new session for whoever comes back from the provider. */
  async finish(returned: URLSearchParams, kept: string): Promise<string> {
    const [state, nonce, verifier] = kept.split(".");
    if (!state || !nonce || !verifier || returned.get("state") !== state) throw new WikiError(400, "The sign-in took too long, or started in another browser. Start again.");
    const code = returned.get("code");
    if (!code) throw new WikiError(401, `The identity provider did not sign you in: ${returned.get("error_description") ?? returned.get("error") ?? "no reason given"}.`);
    const provider = await this.provider();
    const { payload } = await jwtVerify(await this.exchange(provider, code, verifier), provider.keys, {
      issuer: provider.issuer, audience: this.options.clientId, requiredClaims: ["sub", "exp", "iat"], clockTolerance: 30,
    });
    if (payload.nonce !== nonce) throw new WikiError(401, "The answer of the identity provider belongs to another sign-in. Start again.");
    const text = (value: unknown): string => (typeof value === "string" ? value.trim() : "");
    const verified = payload.email_verified === true || (this.options.trustEmail === true && payload.email_verified !== false);
    return this.principals.signIn({
      subject: `${provider.issuer} ${payload.sub}`, email: verified ? text(payload.email).toLowerCase() : "",
      name: text(payload.name) || text(payload.preferred_username), role: this.options.role,
    });
  }

  private async exchange(provider: Provider, code: string, verifier: string): Promise<string> {
    const { clientId, clientSecret } = this.options;
    const body = new URLSearchParams({ grant_type: "authorization_code", code, redirect_uri: this.callback, code_verifier: verifier });
    const headers: Record<string, string> = { accept: "application/json" };
    const methods = provider.token_endpoint_auth_methods_supported;
    if (clientSecret && (!methods || methods.includes("client_secret_basic"))) {
      headers.authorization = `Basic ${Buffer.from(`${encodeURIComponent(clientId)}:${encodeURIComponent(clientSecret)}`).toString("base64")}`;
    } else {
      body.set("client_id", clientId);
      if (clientSecret) body.set("client_secret", clientSecret);
    }
    const response = await fetch(provider.token_endpoint, { method: "POST", headers, body, redirect: "error", signal: AbortSignal.timeout(15_000) });
    const answer = await response.json().catch(() => ({})) as { id_token?: string; error?: string };
    if (!response.ok || !answer.id_token) throw new Error(`The identity provider refused the code: ${response.status} ${answer.error ?? ""}`);
    return answer.id_token;
  }

  private async provider(): Promise<Provider> {
    if (this.found) return this.found;
    const issuer = this.options.issuer.replace(/\/$/, "");
    const response = await fetch(`${issuer}/.well-known/openid-configuration`, { signal: AbortSignal.timeout(15_000) });
    if (!response.ok) throw new Error(`The identity provider ${issuer} answered ${response.status}.`);
    const found = await response.json() as Omit<Provider, "keys">;
    if (found.issuer?.replace(/\/$/, "") !== issuer) throw new Error(`The identity provider says it is ${found.issuer}, not ${issuer}.`);
    this.found = { ...found, keys: createRemoteJWKSet(new URL(found.jwks_uri)) };
    return this.found;
  }
}
