//! The documents as files and as one zip: what `apps/server/test/files.test.ts` asks of
//! `files.ts`, and the cases of `fixtures/server/files.json`.
//!
//! The file was made by running `contentOf` and `zipOf` of `apps/server/src/files.ts` in Node,
//! with the clock in UTC: on base64 that is whole, cut and dirty, and on six lists of
//! documents. For a zip it holds what the directory of the archive of `fflate` says of each
//! entry, with the SHA-256 of its bytes, and the archive of this server must say the same.
//! `apps/server/test/fixtures.test.ts` writes it and says how.
//!
//! The archive is also opened by `unzip -t` and by `unzipSync` of `fflate`, the reader of
//! `files.test.ts`, where the machine has them. The last tests of this file are the ones of
//! `files.test.ts` with a wiki that was filled: the export, a file that is not an image, and an
//! import over what exists. The three of "the mirror in git" wait for `mirror`, as
//! `docs/server-in-rust.md` lists.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use kit::Kit;
use lonely_wiki_core::{Kind, is_bytes, kind_of};
use lonely_wiki_server::db::Moment;
use lonely_wiki_server::files::{Leaf, Today, content_of, zip_of};
use lonely_wiki_server::principals::{self, Principal, Role};
use lonely_wiki_server::store::Files;
use lonely_wiki_server::stories::Stories;
use lonely_wiki_server::wiki::{Does, EditInput, Submit, Wiki, everything};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[derive(Deserialize)]
struct Fixture {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    call: String,
    args: Vec<Value>,
    expected: Value,
}

fn fixture() -> Fixture {
    let folder = std::env::var("SERVER_FIXTURES").map_or_else(|_| root().join("fixtures/server"), PathBuf::from);
    serde_json::from_str(&std::fs::read_to_string(folder.join("files.json")).unwrap()).unwrap()
}

/// A document as a case writes it, with the time in milliseconds.
#[derive(Deserialize)]
struct Written {
    path: String,
    kind: Kind,
    content: String,
    updated_at: i64,
}

impl Written {
    fn leaf(&self) -> Leaf<'_> {
        Leaf { path: &self.path, kind: self.kind, content: &self.content, updated_at: Moment(self.updated_at) }
    }
}

/// An entry of an archive, as its directory describes it, with its bytes.
struct Entry {
    name: String,
    flags: u16,
    method: u16,
    time: u32,
    crc: u32,
    size: u32,
    bytes: Vec<u8>,
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// Reads an archive from its end, as a program that opens a zip does, and checks that what
/// stands before the bytes of each entry is what the directory says.
fn entries(zip: &[u8]) -> Vec<Entry> {
    let end = zip.len() - 22;
    assert_eq!(u32_at(zip, end), 0x0605_4b50, "the archive ends with its directory");
    assert_eq!(u16_at(zip, end + 8), u16_at(zip, end + 10), "one part");
    let mut at = u32_at(zip, end + 16) as usize;
    assert_eq!(at + u32_at(zip, end + 12) as usize, end, "the directory ends where the archive says");
    let mut found = Vec::new();
    for _ in 0..u16_at(zip, end + 10) {
        assert_eq!(u32_at(zip, at), 0x0201_4b50, "an entry of the directory");
        assert_eq!((u16_at(zip, at + 4), u16_at(zip, at + 6)), (20, 20), "made by and for version 2.0");
        let (packed, name_length, local) =
            (u32_at(zip, at + 20) as usize, usize::from(u16_at(zip, at + 28)), u32_at(zip, at + 42) as usize);
        assert_eq!((u16_at(zip, at + 30), u16_at(zip, at + 32)), (0, 0), "no extra field and no comment");
        assert_eq!(u32_at(zip, local), 0x0403_4b50, "the entry starts where the directory says");
        assert_eq!(zip[local + 4..local + 30], zip[at + 6..at + 32], "both headers of an entry say the same");
        let name = &zip[at + 46..at + 46 + name_length];
        assert_eq!(&zip[local + 30..local + 30 + name_length], name);
        let kept = &zip[local + 30 + name_length..local + 30 + name_length + packed];
        let method = u16_at(zip, at + 10);
        let mut bytes = Vec::new();
        match method {
            0 => bytes.extend_from_slice(kept),
            8 => drop(flate2::read::DeflateDecoder::new(kept).read_to_end(&mut bytes).unwrap()),
            other => panic!("an entry kept in the way {other}"),
        }
        let mut crc = flate2::Crc::new();
        crc.update(&bytes);
        let entry = Entry {
            name: String::from_utf8(name.to_vec()).unwrap(),
            flags: u16_at(zip, at + 8),
            method,
            time: u32_at(zip, at + 12),
            crc: u32_at(zip, at + 16),
            size: u32_at(zip, at + 24),
            bytes,
        };
        assert_eq!(
            (entry.crc, entry.size as usize),
            (crc.sum(), entry.bytes.len()),
            "{}: the checksum and the size are of its bytes",
            entry.name
        );
        found.push(entry);
        at += 46 + name_length;
    }
    assert_eq!(at, end, "nothing between the directory and the end");
    found
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for group in bytes.chunks(3) {
        let bits = group.iter().fold(0_u32, |bits, byte| bits << 8 | u32::from(*byte)) << (8 * (3 - group.len()));
        for letter in 0..4 {
            out.push(if letter <= group.len() { char::from(LETTERS[(bits >> (18 - 6 * letter) & 63) as usize]) } else { '=' });
        }
    }
    out
}

/// The files of the example wiki as documents: a file of the example goes in as base64.
fn example() -> Vec<Written> {
    fn walk(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() { walk(&path, found) } else { found.push(path) }
        }
    }
    let folder = root().join("examples/payments");
    let mut files = Vec::new();
    walk(&folder, &mut files);
    files.sort();
    files
        .iter()
        .map(|file| {
            let path = file.strip_prefix(&folder).unwrap().to_str().unwrap().to_owned();
            let kind = kind_of(&path).unwrap();
            let bytes = std::fs::read(file).unwrap();
            let content = if is_bytes(Some(kind)) { base64(&bytes) } else { String::from_utf8(bytes).unwrap() };
            Written { path, kind, content, updated_at: 1_798_124_645_678 }
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// describe("the export")

#[test]
fn holds_every_document_at_its_path_and_an_image_as_its_bytes() {
    let mut documents = example();
    assert!(documents.len() > 8);
    documents.push(Written {
        path: "pictures/dot.png".to_owned(),
        kind: Kind::Image,
        content: PIXEL.to_owned(),
        updated_at: 1_798_124_645_678,
    });
    let leaves: Vec<Leaf> = documents.iter().map(Written::leaf).collect();
    let found = entries(&zip_of(&leaves).unwrap());
    assert_eq!(
        found.iter().map(|entry| entry.name.as_str()).collect::<Vec<_>>(),
        documents.iter().map(|one| one.path.as_str()).collect::<Vec<_>>()
    );
    assert_eq!(base64(&found.last().unwrap().bytes), PIXEL);
    assert_eq!(found.last().unwrap().method, 0, "an image is compressed already");
    // A file of the example goes in as base64 and leaves as the same bytes.
    for (document, entry) in documents.iter().zip(&found) {
        let left = if is_bytes(Some(document.kind)) { base64(&entry.bytes) } else { String::from_utf8(entry.bytes.clone()).unwrap() };
        assert_eq!(left, document.content, "{}", document.path);
    }
}

// describe("a file that is not an image"): the part of its first test that asks the export.
#[test]
fn is_kept_as_its_bytes_in_the_export() {
    let pdf = base64(b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n");
    let sheet = base64(b"PK\x03\x04 a workbook, zipped");
    let table = base64(b"bank;fee\nAcquirer Norte;0,8\n");
    let documents: Vec<Written> = [("rules/Fees 2026.pdf", pdf), ("rules/fees.xlsx", sheet), ("rules/fees.csv", table)]
        .into_iter()
        .map(|(path, content)| Written { path: path.to_owned(), kind: Kind::File, content, updated_at: 1_798_124_645_678 })
        .collect();
    let found = entries(&zip_of(&documents.iter().map(Written::leaf).collect::<Vec<_>>()).unwrap());
    assert!(found[0].bytes.starts_with(b"%PDF-1.7"));
    assert_eq!(found[0].name, "rules/Fees 2026.pdf");
    assert_eq!(found[2].bytes, b"bank;fee\nAcquirer Norte;0,8\n");
}

// ---------------------------------------------------------------------------------------------
// The cases that both servers answer

#[test]
fn reads_and_zips_every_case_as_the_typescript_does() {
    let cases = fixture().cases;
    let (mut read, mut zipped) = (0, 0);
    for Case { name, call, args, expected } in &cases {
        match call.as_str() {
            "contentOf" => {
                let (kind, content) = (args[0].as_str().unwrap().parse::<Kind>().ok(), args[1].as_str().unwrap());
                assert_eq!(&json!(base64(&content_of(kind, content))), expected, "{name}");
                read += 1;
            }
            "zipOf" => {
                let documents: Vec<Written> = serde_json::from_value(args[0].clone()).unwrap();
                let answered = match zip_of(&documents.iter().map(Written::leaf).collect::<Vec<_>>()) {
                    Ok(zip) => entries(&zip)
                        .iter()
                        .map(|Entry { name, flags, method, time, crc, size, bytes }| {
                            json!({ "name": name, "flags": flags, "method": method, "time": time, "crc": crc, "size": size, "sha256": sha256(bytes) })
                        })
                        .collect(),
                    Err(refused) => json!({ "refused": refused.to_string() }),
                };
                assert_eq!(&answered, expected, "{name}");
                zipped += 1;
            }
            other => panic!("no call named {other}"),
        }
    }
    assert!(read >= 200 && zipped >= 6, "the file holds the cases");
    println!("{read} contents and {zipped} archives are the ones of the TypeScript");
}

// ---------------------------------------------------------------------------------------------
// The archive in the hands of other programs

/// An archive with names outside ASCII, an empty page, a stored picture and a long page.
fn archive() -> (Vec<Written>, Vec<u8>) {
    let mut documents = example();
    for (path, kind, content) in [
        ("b é.md", Kind::Page, "b".to_owned()),
        ("conceitos/Liquidação.md", Kind::Page, String::new()),
        ("図/絵 😀.png", Kind::Image, PIXEL.to_owned()),
        ("long.md", Kind::Page, "The same line, many times, so that it is worth compressing.\n".repeat(4000)),
    ] {
        documents.push(Written { path: path.to_owned(), kind, content, updated_at: 1_798_124_645_678 });
    }
    let zip = zip_of(&documents.iter().map(Written::leaf).collect::<Vec<_>>()).unwrap();
    (documents, zip)
}

fn kept(name: &str, zip: &[u8]) -> PathBuf {
    let file = std::env::temp_dir().join(format!("lonely-wiki-test-{}-{name}.zip", std::process::id()));
    std::fs::write(&file, zip).unwrap();
    file
}

#[test]
fn opens_with_unzip() {
    let (documents, zip) = archive();
    let file = kept("unzip", &zip);
    let tested = Command::new("unzip").arg("-t").arg(&file).output();
    std::fs::remove_file(&file).unwrap();
    let Ok(tested) = tested else {
        println!("skipped: this machine has no `unzip`");
        return;
    };
    let said = String::from_utf8_lossy(&tested.stdout);
    assert!(tested.status.success(), "unzip -t: {said}{}", String::from_utf8_lossy(&tested.stderr));
    assert!(said.contains("No errors detected"), "{said}");
    assert_eq!(said.lines().filter(|line| line.trim_start().starts_with("testing: ")).count(), documents.len(), "{said}");
}

#[test]
fn opens_with_the_reader_of_the_typescript_tests() {
    const READ: &str = r#"
        import { createHash } from "node:crypto";
        import { readFileSync } from "node:fs";
        import { unzipSync } from "fflate";
        const entries = unzipSync(readFileSync(process.argv[1]));
        console.log(JSON.stringify(Object.entries(entries).map(([name, bytes]) => [name, createHash("sha256").update(bytes).digest("hex")])));
    "#;
    let server = root().join("apps/server");
    if !server.join("node_modules/fflate").exists() {
        println!("skipped: `pnpm install` was not run, so there is no fflate to read with");
        return;
    }
    let (documents, zip) = archive();
    let file = kept("fflate", &zip);
    let read = Command::new("node").args(["--input-type=module", "-e", READ]).arg(&file).current_dir(&server).output();
    std::fs::remove_file(&file).unwrap();
    let Ok(read) = read else {
        println!("skipped: this machine has no `node`");
        return;
    };
    assert!(read.status.success(), "{}", String::from_utf8_lossy(&read.stderr));
    let found: Vec<(String, String)> = serde_json::from_slice(&read.stdout).unwrap();
    let expected: Vec<(String, String)> =
        documents.iter().map(|one| (one.path.clone(), sha256(&content_of(Some(one.kind), &one.content)))).collect();
    assert_eq!(found, expected);
}

// ---------------------------------------------------------------------------------------------
// The tests of `files.test.ts` with a wiki that was filled
// ---------------------------------------------------------------------------------------------

/// `beforeEach` of `files.test.ts`: a wiki, and its owner "Ana Lima".
async fn filled() -> (Kit, Wiki, Principal) {
    let kit = Kit::new().await;
    let wiki =
        Wiki::new(kit.db().clone(), Arc::new(Stories::new(None, kit.state.config().data.join("stories"))), Arc::new(Files::new(None)));
    let (owner, _) = kit.create("Ana Lima", principals::Kind::Person, Role::Owner, None).await;
    (kit, wiki, owner)
}

async fn publish(wiki: &Wiki, owner: &Principal, message: &str, edits: Vec<EditInput>) -> lonely_wiki_server::errors::Result<i32> {
    Ok(wiki.submit(owner, Submit { message: message.to_owned(), publish: true, edits }, &everything).await?.id)
}

async fn exported(wiki: &Wiki) -> Vec<Entry> {
    let contents = wiki.contents().await.unwrap();
    let leaves: Vec<Leaf> = contents
        .iter()
        .map(|document| Leaf { path: &document.path, kind: document.kind, content: &document.content, updated_at: document.updated_at })
        .collect();
    entries(&zip_of(&leaves).unwrap())
}

#[tokio::test]
async fn holds_every_document_of_a_wiki_at_its_path_and_an_image_as_its_bytes() {
    // The files of `examples/payments` are what `exampleEdits()` of the TypeScript gives.
    let (_kit, wiki, owner) = filled().await;
    let example = example();
    let mut edits: Vec<EditInput> = example.iter().map(|one| EditInput::write(&one.path, &one.content, None)).collect();
    edits.push(EditInput::write("pictures/dot.png", PIXEL, None));
    publish(&wiki, &owner, "Fill", edits).await.unwrap();
    let found = exported(&wiki).await;
    let mut names: Vec<&str> = found.iter().map(|entry| entry.name.as_str()).collect();
    names.sort_unstable();
    let list = wiki.list().await.unwrap();
    let mut listed: Vec<&str> = list.iter().map(|one| one["path"].as_str().unwrap()).collect();
    listed.sort_unstable();
    assert_eq!(names, listed);
    assert_eq!(names.len(), example.len() + 1);
    let of = |path: &str| found.iter().find(|entry| entry.name == path).unwrap();
    assert_eq!(base64(&of("pictures/dot.png").bytes), PIXEL);
    // A file of the example goes in as base64 and leaves as the same bytes.
    for document in &example {
        let entry = of(&document.path);
        let left = if is_bytes(Some(document.kind)) { base64(&entry.bytes) } else { String::from_utf8(entry.bytes.clone()).unwrap() };
        assert_eq!(left, document.content, "{}", document.path);
    }
}

#[tokio::test]
async fn is_kept_as_its_bytes_with_versions_in_the_export_and_in_the_search_when_it_is_text() {
    let (_kit, wiki, owner) = filled().await;
    let pdf = base64(b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n");
    let sheet = base64(b"PK\x03\x04 a workbook, zipped");
    let table = base64(b"bank;fee\nAcquirer Norte;0,8\n");
    let attach = vec![
        EditInput::write("rules/Fees 2026.pdf", &pdf, None),
        EditInput::write("rules/fees.xlsx", &sheet, None),
        EditInput::write("rules/fees.csv", &table, None),
    ];
    publish(&wiki, &owner, "Attach", attach).await.unwrap();
    let read = wiki.read("rules/Fees 2026.pdf").await.unwrap();
    assert_eq!((&read["kind"], &read["title"], &read["content"]), (&json!("file"), &json!("Fees 2026"), &json!(pdf)));
    let found = exported(&wiki).await;
    assert!(found.iter().find(|entry| entry.name == "rules/Fees 2026.pdf").unwrap().bytes.starts_with(b"%PDF-1.7"));
    let norte = wiki.search("Norte", None, &[]).await.unwrap();
    assert_eq!(norte.iter().map(|one| one["path"].as_str().unwrap()).collect::<Vec<_>>(), ["rules/fees.csv"]);
    let csv = wiki.read("rules/fees.csv").await.unwrap();
    let revision = i32::try_from(csv["revision"].as_i64().unwrap()).unwrap();
    let next = base64(b"bank;fee\nAcquirer Sul;0,9\n");
    publish(&wiki, &owner, "New fee", vec![EditInput::write("rules/fees.csv", &next, Some(revision))]).await.unwrap();
    assert_eq!(wiki.history(i32::try_from(csv["id"].as_i64().unwrap()).unwrap()).await.unwrap().len(), 2);
}

#[tokio::test]
async fn is_refused_when_its_bytes_are_not_what_its_name_says() {
    let (_kit, wiki, _) = filled().await;
    let pdf = base64(b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n");
    let reports = wiki
        .check(
            vec![
                EditInput::write("a.pdf", PIXEL, None),
                EditInput::write("b.docx", &pdf, None),
                EditInput::write("c.csv", "bank;fee", None),
                EditInput::write("d.txt", &base64(b"a\x00b"), None),
            ],
            &everything,
        )
        .await
        .unwrap();
    assert_eq!(reports.iter().map(|one| !one.problems.is_empty()).collect::<Vec<_>>(), [true, true, true, true]);
    let refused = wiki.check(vec![EditInput::write("e.exe", &pdf, None)], &everything).await.unwrap_err();
    assert!(refused.to_string().contains("extension of a known kind"), "{refused}");
    assert!(reports[0].problems.join(",").contains("not a file of the type application/pdf"), "{:?}", reports[0].problems);
    assert!(reports[2].problems.join(",").contains("in base64"), "{:?}", reports[2].problems);
}

#[tokio::test]
async fn says_what_each_file_does_and_leaves_out_what_is_the_same() {
    let (_kit, wiki, owner) = filled().await;
    publish(&wiki, &owner, "Fill", vec![EditInput::write("a.md", "a", None), EditInput::write("b.md", "b", None)]).await.unwrap();
    let revision = i32::try_from(wiki.read("b.md").await.unwrap()["revision"].as_i64().unwrap()).unwrap();
    let edits =
        || vec![EditInput::write("a.md", "a", None), EditInput::write("b.md", "B", Some(revision)), EditInput::write("c.md", "c", None)];
    let does: Vec<Does> = wiki.check(edits(), &everything).await.unwrap().iter().map(|report| report.does).collect();
    assert_eq!(does, [Does::Nothing, Does::Edit, Does::Create]);
    let id = publish(&wiki, &owner, "Import", edits()).await.unwrap();
    let change = wiki.change(id, &everything).await.unwrap();
    assert_eq!(change.edits.iter().map(|edit| edit.path.as_str()).collect::<Vec<_>>(), ["b.md", "c.md"]);
    let again = publish(&wiki, &owner, "Again", vec![EditInput::write("a.md", "a", None)]).await.unwrap_err();
    assert!(again.to_string().contains("Nothing changes"), "{again}");
}

/// `GET /api/export`: the archive of what who asks may read, named after the day of the clock.
#[tokio::test]
async fn sends_the_export_named_after_its_day() {
    let kit = Kit::new().await;
    kit.state.put(Today(Arc::new(|| 1_798_124_645_678)));
    let (_, owner) = kit.create("Ana Lima", principals::Kind::Person, Role::Owner, None).await;
    let (_, reader) = kit.create("Rui", principals::Kind::Person, Role::Reader, None).await;
    let edits = json!([
        { "action": "write", "path": "notes/Olá.md", "content": "# Olá\n" },
        { "action": "write", "path": "staff/Pay.md", "content": "salary" },
        { "action": "write", "path": "pictures/dot.png", "content": PIXEL },
    ]);
    assert_eq!(kit.bearer(&owner, "/api/changes", Some(json!({ "message": "Fill", "publish": true, "edits": edits }))).await.status, 200);
    kit.bearer(&owner, "/api/closed", Some(json!({ "folder": "staff", "readers": [] }))).await;

    let whole = kit.bearer(&owner, "/api/export", None).await;
    assert_eq!((whole.status, whole.header("content-type")), (200, "application/zip"));
    assert_eq!(whole.header("content-disposition"), "attachment; filename=\"wiki-2026-12-24.zip\"");
    let found = entries(&whole.bytes);
    assert_eq!(found.iter().map(|entry| entry.name.as_str()).collect::<Vec<_>>(), ["notes/Olá.md", "pictures/dot.png", "staff/Pay.md"]);
    assert_eq!(String::from_utf8(found[0].bytes.clone()).unwrap(), "# Olá\n");
    assert_eq!(base64(&found[1].bytes), PIXEL);
    // A reader gets what a reader reads, and a stranger nothing.
    let part = entries(&kit.bearer(&reader, "/api/export", None).await.bytes);
    assert_eq!(part.iter().map(|entry| entry.name.as_str()).collect::<Vec<_>>(), ["notes/Olá.md", "pictures/dot.png"]);
    assert_eq!(kit.bearer("", "/api/export", None).await.status, 401);
}
