//! Optional OTLP/HTTP export. Only route templates, standard methods, status
//! codes and durations leave the wiki. Never forward arbitrary application
//! output: the first line for an owner can include a one-use credential.
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::{MatchedPath, Request, State};
use axum::http::{HeaderMap, Method};
use axum::middleware::Next;
use axum::response::Response;
use opentelemetry::context::FutureExt as _;
use opentelemetry::logs::{LogRecord as _, Logger as _, LoggerProvider as _, Severity};
use opentelemetry::metrics::{Counter, Histogram, MeterProvider as _};
use opentelemetry::propagation::{Extractor, TextMapPropagator as _};
use opentelemetry::trace::{SpanKind, Status, TraceContextExt as _, Tracer as _, TracerProvider as _};
use opentelemetry::{Context, KeyValue};
use opentelemetry_otlp::{LogExporter, MetricExporter, SpanExporter, WithHttpConfig as _};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::logs::{SdkLogger, SdkLoggerProvider};
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::propagation::TraceContextPropagator;
use opentelemetry_sdk::trace::{SdkTracer, SdkTracerProvider};

const SERVICE: &str = "lonely-wiki";
const METHOD: &str = "http.request.method";
const ROUTE: &str = "http.route";
const CODE: &str = "http.response.status_code";

/// Providers owned by one running server. Exports run on background workers.
pub struct Telemetry {
    traces: SdkTracerProvider,
    logs: SdkLoggerProvider,
    metrics: SdkMeterProvider,
    tracer: SdkTracer,
    logger: SdkLogger,
    requests: Counter<u64>,
    sign_ins: Counter<u64>,
    duration: Histogram<f64>,
    outbound: Histogram<f64>,
}

fn setting(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

impl Telemetry {
    /// Enable all three signals only when the operator supplies a collector.
    ///
    /// # Errors
    /// Fails before serving if the exporter configuration is invalid.
    pub async fn start() -> Result<Option<Arc<Self>>, &'static str> {
        if setting("OTEL_SDK_DISABLED").is_some_and(|v| v.eq_ignore_ascii_case("true")) {
            return Ok(None);
        }
        let Some(endpoint) = setting("OTEL_EXPORTER_OTLP_ENDPOINT") else {
            return Ok(None);
        };
        for address in std::iter::once(endpoint)
            .chain(["TRACES", "METRICS", "LOGS"].into_iter().filter_map(|signal| setting(&format!("OTEL_EXPORTER_OTLP_{signal}_ENDPOINT"))))
        {
            if !url::Url::parse(&address).is_ok_and(|url| {
                matches!(url.scheme(), "https" | "http")
                    && url.host_str().is_some()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.query().is_none()
                    && url.fragment().is_none()
            }) {
                return Err("Use an HTTP or HTTPS collector URL without credentials, query or fragment.");
            }
        }
        tokio::task::spawn_blocking(Self::build).await.map_err(|_| "Cannot start OpenTelemetry.")?.map(|s| Some(Arc::new(s)))
    }

    fn build() -> Result<Self, &'static str> {
        let resource = Resource::builder()
            .with_service_name(setting("OTEL_SERVICE_NAME").unwrap_or_else(|| SERVICE.to_owned()))
            .with_attribute(KeyValue::new("service.version", env!("CARGO_PKG_VERSION")))
            .build();
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(1))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| "Cannot start OTLP HTTP client.")?;
        let spans =
            SpanExporter::builder().with_http().with_http_client(client.clone()).build().map_err(|_| "Invalid OTLP trace exporter.")?;
        let records =
            LogExporter::builder().with_http().with_http_client(client.clone()).build().map_err(|_| "Invalid OTLP log exporter.")?;
        let measurements =
            MetricExporter::builder().with_http().with_http_client(client).build().map_err(|_| "Invalid OTLP metric exporter.")?;
        let traces = SdkTracerProvider::builder().with_resource(resource.clone()).with_batch_exporter(spans).build();
        let logs = SdkLoggerProvider::builder().with_resource(resource.clone()).with_batch_exporter(records).build();
        let metrics = SdkMeterProvider::builder().with_resource(resource).with_periodic_exporter(measurements).build();
        let meter = metrics.meter(SERVICE);
        let histogram = |name| {
            meter
                .f64_histogram(name)
                .with_unit("s")
                .with_boundaries(vec![0.005, 0.01, 0.025, 0.05, 0.075, 0.1, 0.25, 0.5, 0.75, 1.0, 2.5, 5.0, 7.5, 10.0, 30.0])
                .build()
        };
        Ok(Self {
            tracer: traces.tracer(SERVICE),
            logger: logs.logger(SERVICE),
            sign_ins: meter.u64_counter("wiki.iam.sign_ins").build(),
            requests: meter.u64_counter("wiki.http.server.requests").build(),
            duration: histogram("http.server.request.duration"),
            outbound: histogram("http.client.request.duration"),
            traces,
            logs,
            metrics,
        })
    }

    /// Drain the three queues concurrently within the server's shutdown window.
    pub async fn shutdown(self: Arc<Self>) {
        let timeout = Duration::from_millis(1300);
        let (traces, logs, metrics) = (self.traces.clone(), self.logs.clone(), self.metrics.clone());
        let results = tokio::join!(
            tokio::task::spawn_blocking(move || traces.shutdown_with_timeout(timeout)),
            tokio::task::spawn_blocking(move || logs.shutdown_with_timeout(timeout)),
            tokio::task::spawn_blocking(move || metrics.shutdown_with_timeout(timeout))
        );
        if !matches!(results, (Ok(Ok(())), Ok(Ok(())), Ok(Ok(())))) {
            eprintln!("OpenTelemetry could not export all pending data.");
        }
    }
}

// Accept a W3C parent without carrying arbitrary tracestate or baggage.
struct Parent<'a>(&'a HeaderMap);
impl Extractor for Parent<'_> {
    fn get(&self, name: &str) -> Option<&str> {
        if name == "traceparent" { self.0.get(name)?.to_str().ok() } else { None }
    }
    fn keys(&self) -> Vec<&str> {
        vec!["traceparent"]
    }
}

fn method(value: &Method) -> &'static str {
    match value.as_str() {
        "GET" => "GET",
        "POST" => "POST",
        "PUT" => "PUT",
        "PATCH" => "PATCH",
        "DELETE" => "DELETE",
        "HEAD" => "HEAD",
        "OPTIONS" => "OPTIONS",
        "CONNECT" => "CONNECT",
        "TRACE" => "TRACE",
        _ => "_OTHER",
    }
}

pub(crate) async fn observe(State(t): State<Arc<Telemetry>>, request: Request, next: Next) -> Response {
    let started = Instant::now();
    let route = request.extensions().get::<MatchedPath>().map_or("unmatched", MatchedPath::as_str).to_owned();
    let verb = method(request.method());
    let parent = TraceContextPropagator::new().extract(&Parent(request.headers()));
    let span = t.tracer.span_builder(format!("{verb} {route}")).with_kind(SpanKind::Server).start_with_context(&t.tracer, &parent);
    let cx = parent.with_span(span).with_value(t.clone());
    let response = next.run(request).with_context(cx.clone()).await;
    let duration = started.elapsed().as_secs_f64();
    let status = response.status();
    let code = i64::from(status.as_u16());
    let attrs = [KeyValue::new(METHOD, verb), KeyValue::new(ROUTE, route.clone()), KeyValue::new(CODE, code)];
    t.requests.add(1, &attrs);
    t.duration.record(duration, &attrs);
    let span = cx.span();
    span.set_attributes(attrs);
    let severity = if status.is_server_error() {
        span.set_status(Status::error("HTTP server error"));
        Severity::Error
    } else if status.is_client_error() {
        Severity::Warn
    } else {
        Severity::Info
    };
    let mut log = t.logger.create_log_record();
    log.set_event_name("wiki.http.request");
    log.set_body("wiki.http.request".into());
    log.set_severity_number(severity);
    let id = span.span_context();
    log.set_trace_context(id.trace_id(), id.span_id(), Some(id.trace_flags()));
    log.add_attribute(METHOD, verb);
    log.add_attribute(ROUTE, route);
    log.add_attribute(CODE, code);
    log.add_attribute("duration_seconds", duration);
    t.logger.emit(log);
    span.end();
    response
}

/// Time calls made while handling a request. Do not send identifiers to
/// arbitrary destinations such as user-configured webhooks.
pub(crate) async fn outbound(
    method_name: Method,
    call: impl Future<Output = Result<crate::fetch::Answer, crate::fetch::Failure>>,
) -> Result<crate::fetch::Answer, crate::fetch::Failure> {
    let parent = Context::current();
    let Some(t) = parent.get::<Arc<Telemetry>>() else {
        return call.await;
    };
    let verb = method(&method_name);
    let started = Instant::now();
    let span = t.tracer.span_builder(verb).with_kind(SpanKind::Client).start_with_context(&t.tracer, &parent);
    let cx = parent.with_span(span);
    let result = call.with_context(cx.clone()).await;
    let mut attrs = vec![KeyValue::new(METHOD, verb)];
    if let Ok(answer) = &result {
        attrs.push(KeyValue::new(CODE, i64::from(answer.status)));
    } else {
        attrs.push(KeyValue::new("error.type", "transport"));
    }
    if !result.as_ref().is_ok_and(|answer| answer.status < 400) {
        cx.span().set_status(Status::error("HTTP client error"));
    }
    t.outbound.record(started.elapsed().as_secs_f64(), &attrs);
    cx.span().set_attributes(attrs);
    cx.span().end();
    result
}

/// Both outcomes redirect the browser, so HTTP status alone cannot count refusals.
pub(crate) fn sign_in(provider: &'static str, accepted: bool) {
    let cx = Context::current();
    let Some(t) = cx.get::<Arc<Telemetry>>() else { return };
    let outcome = if accepted { "accepted" } else { "refused" };
    let attrs = [KeyValue::new("wiki.iam.provider", provider), KeyValue::new("wiki.iam.outcome", outcome)];
    t.sign_ins.add(1, &attrs);
    cx.span().set_attributes(attrs);
    let mut log = t.logger.create_log_record();
    log.set_event_name("wiki.iam.sign_in");
    log.set_body("wiki.iam.sign_in".into());
    log.set_severity_number(if accepted { Severity::Info } else { Severity::Warn });
    log.add_attribute("wiki.iam.provider", provider);
    log.add_attribute("wiki.iam.outcome", outcome);
    t.logger.emit(log);
}
