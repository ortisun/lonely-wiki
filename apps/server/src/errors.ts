/** A request the wiki refuses, with a message for the person or the agent that made it. */
export class WikiError extends Error {
  readonly status: 400 | 401 | 403 | 404 | 409 | 422 | 429 | 502;
  readonly details: unknown;

  constructor(status: WikiError["status"], message: string, details?: unknown) {
    super(message);
    this.status = status;
    this.details = details;
  }
}
