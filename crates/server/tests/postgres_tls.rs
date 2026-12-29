//! Exercise the real pool, including migrations, against the two disposable servers
//! started by `tools/test-postgres-tls.sh`. No production database is used.

#![allow(clippy::unwrap_used, reason = "a failing connection must fail the test")]

use wiki_pp_server::db::{Db, Queries as _};

const SESSION: &str = "select ssl, version from pg_stat_ssl where pid = pg_backend_pid()";

#[tokio::test]
#[ignore = "tools/test-postgres-tls.sh supplies temporary certificates and PostgreSQL servers"]
async fn postgres_tls() {
    let secure = std::env::var("TLS_TEST_URL").unwrap();
    let plain = std::env::var("PLAIN_TEST_URL").unwrap();
    let ca = std::env::var("TLS_TEST_CA").unwrap();
    let verified = format!("{secure}?sslmode=verify-full&sslrootcert={ca}&channel_binding=require");
    let db = Db::open(&verified, None).await.unwrap();
    let first = db.begin().await.unwrap();
    let second = db.begin().await.unwrap();
    for tx in [&first, &second] {
        let row = tx.one(SESSION, &[]).await.unwrap();
        assert!(row.get::<_, bool>("ssl"));
        assert!(matches!(row.get::<_, &str>("version"), "TLSv1.2" | "TLSv1.3"));
    }
    first.rollback().await.unwrap();
    second.rollback().await.unwrap();
    db.close();

    for params in ["sslmode=require&", "", "sslmode=verify-full&sslnegotiation=direct&"] {
        let db = Db::connect(&format!("{secure}?{params}sslrootcert={ca}"), 1, None).unwrap();
        assert!(db.one(SESSION, &[]).await.unwrap().get::<_, bool>("ssl"));
        db.close();
    }
    for address in [
        secure.clone(),                      // the default must also refuse an untrusted authority
        format!("{secure}?sslmode=require"), // untrusted authority
        format!("{secure}?sslmode=prefer"),  // a certificate error must not cause a plaintext retry
        verified.replace("@localhost:", "@127.0.0.1:"),
        format!("{plain}?sslmode=require"),
        format!("{plain}?sslmode=verify-full"),
        format!("{plain}?sslrootcert={ca}"),
    ] {
        let db = Db::connect(&address, 1, None).unwrap();
        assert!(db.one(SESSION, &[]).await.is_err());
        db.close();
    }
    for suffix in ["", "?sslmode=prefer", "?sslmode=disable"] {
        let db = Db::connect(&format!("{plain}{suffix}"), 1, None).unwrap();
        assert!(!db.one(SESSION, &[]).await.unwrap().get::<_, bool>("ssl"));
        db.close();
    }
}
