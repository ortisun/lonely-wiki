//! TLS policy for PostgreSQL only. A database CA never becomes a trust anchor for
//! HTTP requests, mail or other services.

use percent_encoding::percent_decode_str;
use rustls::pki_types::{CertificateDer, pem::PemObject as _};
use rustls::{ClientConfig, RootCertStore};
use tokio_postgres::Config;
use tokio_postgres::config::{SslMode, SslNegotiation};
use tokio_postgres_rustls::MakeRustlsConnect;

use crate::errors::{Error, Result};

fn decode(value: &str) -> Result<std::borrow::Cow<'_, str>> {
    percent_decode_str(value).decode_utf8().map_err(|_| Error::internal("Invalid encoding in DATABASE_URL."))
}

/// Leave credentials, multi-host addresses and unrelated parameters in the driver's
/// original spelling. In particular, the driver treats '+' as a literal plus.
pub(super) fn parse(address: &str) -> Result<(Config, Option<String>)> {
    let mut root = None;
    let mut mode = None;
    let mut normalized;
    let mut url = address;
    if let Some((prefix, query)) = address.split_once('?')
        && (prefix.starts_with("postgresql://") || prefix.starts_with("postgres://"))
    {
        let mut parameters = Vec::new();
        for pair in query.split('&').filter(|part| !part.is_empty()) {
            let Some((name, value)) = pair.split_once('=') else {
                return Err(Error::internal("Expected a name and value in DATABASE_URL."));
            };
            match &*decode(name)? {
                "sslrootcert" => {
                    if root.is_some() || value.is_empty() {
                        return Err(Error::internal("Set sslrootcert once to a PEM file in DATABASE_URL."));
                    }
                    root = Some(decode(value)?.into_owned());
                }
                "sslmode" => {
                    if mode.is_some() {
                        return Err(Error::internal("Set sslmode only once in DATABASE_URL."));
                    }
                    mode = Some(match &*decode(value)? {
                        "disable" => SslMode::Disable,
                        "prefer" => SslMode::Prefer,
                        "require" | "verify-full" => SslMode::Require,
                        _ => return Err(Error::internal("Use sslmode=verify-full, require, prefer or disable in DATABASE_URL.")),
                    });
                }
                _ => parameters.push(pair),
            }
        }
        normalized = prefix.to_owned();
        if !parameters.is_empty() {
            normalized.push('?');
            normalized.push_str(&parameters.join("&"));
        }
        url = &normalized;
    }
    // Never put the address, its credentials or arbitrary parameter values into logs.
    let mut config = url.parse::<Config>().map_err(|_| Error::internal("Invalid PostgreSQL address in DATABASE_URL."))?;
    if root.is_some() {
        if matches!(mode, Some(SslMode::Disable | SslMode::Prefer)) {
            return Err(Error::internal("sslrootcert requires TLS. Use sslmode=verify-full in DATABASE_URL."));
        }
        mode = Some(SslMode::Require);
    }
    if let Some(mode) = mode {
        config.ssl_mode(mode);
    }
    Ok((config, root))
}

fn roots(file: Option<&str>) -> Result<RootCertStore> {
    let Some(file) = file else {
        return Ok(RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() });
    };
    let mut store = RootCertStore::empty();
    let certificates = CertificateDer::pem_file_iter(file).map_err(|_| Error::internal("Cannot open the PostgreSQL sslrootcert file."))?;
    for cert in certificates {
        let cert = cert.map_err(|_| Error::internal("Invalid PEM in the PostgreSQL sslrootcert file."))?;
        store.add(cert).map_err(|_| Error::internal("Invalid CA certificate in the PostgreSQL sslrootcert file."))?;
    }
    if store.is_empty() {
        return Err(Error::internal("The PostgreSQL sslrootcert file contains no CA certificates."));
    }
    Ok(store)
}

/// Build once per pool. The connector checks the certificate against the host
/// chosen by the driver on every new connection.
pub(super) fn connector(config: &Config, file: Option<&str>) -> Result<MakeRustlsConnect> {
    let mut tls = ClientConfig::builder_with_provider(rustls::crypto::aws_lc_rs::default_provider().into())
        .with_safe_default_protocol_versions()
        .map_err(Error::internal)?
        .with_root_certificates(roots(file)?)
        .with_no_client_auth();
    if config.get_ssl_negotiation() == SslNegotiation::Direct {
        tls.alpn_protocols = vec![b"postgresql".to_vec()];
    }
    Ok(MakeRustlsConnect::new(tls))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verified_uri_keeps_driver_parameters_and_decodes_the_ca_path_once() -> Result<()> {
        let (config, root) =
            parse("postgresql://user:a%40b@db:5433/wiki?sslmode=verify-full&application_name=x+y&sslrootcert=%2Ftls%2Fmy%20ca%2B.crt")?;
        assert_eq!(config.get_ssl_mode(), SslMode::Require);
        assert_eq!(config.get_password(), Some(&b"a@b"[..]));
        assert_eq!(config.get_ports(), &[5433]);
        assert_eq!(config.get_application_name(), Some("x+y"));
        assert_eq!(root.as_deref(), Some("/tls/my ca+.crt"));
        Ok(())
    }

    #[test]
    fn invalid_or_ambiguous_tls_options_do_not_expose_credentials() {
        for query in [
            "sslmode=verify-none",
            "sslmode=verify-full&ssl%6dode=disable",
            "sslrootcert=one&sslrootcert=two",
            "sslrootcert=",
            "sslmode=disable&sslrootcert=ca.crt",
            "sslmode=prefer&sslrootcert=ca.crt",
            "sslrootcert=/nonexistent/wiki-postgres-ca.crt",
        ] {
            let url = format!("postgres://me:private-password@db/wiki?{query}");
            let Err(error) = super::super::Db::connect(&url, 1, None) else { panic!("accepted {query}") };
            assert!(!error.to_string().contains("private-password"));
        }
    }
}
