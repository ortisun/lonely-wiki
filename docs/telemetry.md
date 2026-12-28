# Logs, metrics and traces

The Rust server can send all three signals to an OpenTelemetry collector. Export is off until you set a collector address. The local owner link stays on standard output. Existing console output is never copied into OpenTelemetry.

## Connect a collector

Enable the OTLP HTTP receiver on a collector you trust. Set these variables in the server environment or in the installation's `deploy/.env`, then restart the wiki.

```sh
OTEL_EXPORTER_OTLP_ENDPOINT=https://collector.example.com:4318
OTEL_SERVICE_NAME=lonely-wiki
OTEL_RESOURCE_ATTRIBUTES=deployment.environment.name=production
OTEL_METRIC_EXPORT_INTERVAL=60000
```

The endpoint is a base address. The SDK sends protobuf to `/v1/logs`, `/v1/metrics` and `/v1/traces` below it. Use HTTPS outside a trusted private network. A collector on the same host as the process can listen on `http://127.0.0.1:4318`. For containers, use the collector's address on a shared network. A loopback address inside the wiki container reaches only that container.

For authentication, inject `OTEL_EXPORTER_OTLP_HEADERS` from a secret store in [OTLP header format](https://opentelemetry.io/docs/languages/sdk-configuration/otlp-exporter/). Keep credentials out of the address, resource attributes and source control. Redirects are disabled. The metric interval is in milliseconds. To stop export, remove the endpoint or set `OTEL_SDK_DISABLED=true` and restart.

## Check the result

Request `/health` and look for service `lonely-wiki` in the collector's destination. Allow one metric interval. A successful request produces a server span called `GET /health`, a log named `wiki.http.request` with the same trace and span IDs, and a measurement with status 200. The server accepts the W3C `traceparent` header. It ignores incoming baggage and trace state.

| Question | Where to look |
|---|---|
| Which routes are failing? | Group the rate of `wiki.http.server.requests` by `http.route`, `http.request.method` and `http.response.status_code`. Compare 5xx responses with the total. |
| What is slow? | Compare p95 of `http.server.request.duration` and `http.client.request.duration` in seconds. Inspect the client spans under a slow request. They cover calls through the server's shared HTTP client. |
| Why does a login redirect back to sign-in? | Filter `wiki.iam.sign_ins` and `wiki.iam.sign_in` by `wiki.iam.provider` and `wiki.iam.outcome`. OIDC callbacks record `accepted` or `refused` even though both return a redirect. Follow the trace ID to the request and its provider calls. |

Server duration ends when the handler returns a response. It excludes time spent streaming a body or holding a WebSocket open. Routes are templates or `unmatched`. The exporter omits document names, request and response bodies, raw addresses, query strings, cookies, authentication headers, email addresses and error messages. No tracing headers are added to third-party requests.

The SDK batches exports on background workers. The wiki continues serving if a collector is unavailable. Batches can be lost during an outage or forced shutdown. A normal shutdown drains the three queues concurrently within the server's shutdown window. If data is missing, check the receiver protocol, network access, TLS trust, credentials and collector errors.
