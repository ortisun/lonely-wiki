//! The kinds of document of the wiki. The extension of the path decides the kind, so that a
//! folder of exported files opens in any other tool. Ports `packages/core/src/kinds.ts`.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::js::{len16, slice16};

/// What a document is, decided by the extension of its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A page of Markdown, `.md`.
    Page,
    /// A story of lonely-chart, `.lcl` or `.lcl.xml`.
    LonelyChart,
    /// An Excalidraw drawing, `.excalidraw`.
    Excalidraw,
    /// A draw.io diagram, `.drawio`.
    Drawio,
    /// A BPMN process, `.bpmn`.
    Bpmn,
    /// A Mermaid diagram, `.mmd`.
    Mermaid,
    /// An image: `.png`, `.jpg`, `.jpeg`, `.gif` or `.webp`.
    Image,
    /// A file that is downloaded, such as a PDF or a spreadsheet.
    File,
}

impl Kind {
    /// The name of the kind as the database and the API write it.
    ///
    /// ```
    /// use lonely_wiki_core::Kind;
    /// assert_eq!(Kind::LonelyChart.as_str(), "lonely-chart");
    /// ```
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::LonelyChart => "lonely-chart",
            Self::Excalidraw => "excalidraw",
            Self::Drawio => "drawio",
            Self::Bpmn => "bpmn",
            Self::Mermaid => "mermaid",
            Self::Image => "image",
            Self::File => "file",
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A text that names no kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownKind(pub String);

impl fmt::Display for UnknownKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "`{}` is not a kind of document", self.0)
    }
}

impl std::error::Error for UnknownKind {}

impl FromStr for Kind {
    type Err = UnknownKind;

    /// Reads the name that [`Kind::as_str`] writes.
    fn from_str(name: &str) -> Result<Self, Self::Err> {
        KINDS.iter().map(|info| info.kind).find(|kind| kind.as_str() == name).ok_or_else(|| UnknownKind(name.to_owned()))
    }
}

/// A kind with the extensions that name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct KindInfo {
    /// The kind.
    pub kind: Kind,
    /// The extensions, the preferred one first.
    pub extensions: &'static [&'static str],
    /// The name of the kind for a person.
    pub label: &'static str,
}

/// Every kind, in the order in which the screens offer them.
pub const KINDS: [KindInfo; 8] = [
    KindInfo { kind: Kind::Page, extensions: &[".md"], label: "Page" },
    KindInfo { kind: Kind::LonelyChart, extensions: &[".lcl", ".lcl.xml"], label: "lonely-chart story" },
    KindInfo { kind: Kind::Excalidraw, extensions: &[".excalidraw"], label: "Excalidraw drawing" },
    KindInfo { kind: Kind::Drawio, extensions: &[".drawio"], label: "draw.io diagram" },
    KindInfo { kind: Kind::Bpmn, extensions: &[".bpmn"], label: "BPMN process" },
    KindInfo { kind: Kind::Mermaid, extensions: &[".mmd"], label: "Mermaid diagram" },
    KindInfo { kind: Kind::Image, extensions: &[".png", ".jpg", ".jpeg", ".gif", ".webp"], label: "Image" },
    KindInfo {
        kind: Kind::File,
        extensions: &[".pdf", ".docx", ".xlsx", ".pptx", ".odt", ".ods", ".odp", ".csv", ".txt", ".zip"],
        label: "File",
    },
];

/// The most a document holds, in bytes of its content. An image or a file counts as its base64.
pub const MAX_CONTENT: usize = 8 * 1024 * 1024;

/// The largest image or file, in its own bytes: base64 writes three bytes as four letters.
pub const MAX_BYTES: usize = (MAX_CONTENT / 4) * 3;

/// An image and a file are bytes, which the wiki holds in base64. Every other kind is text.
///
/// ```
/// use lonely_wiki_core::{Kind, is_bytes};
/// assert!(is_bytes(Some(Kind::Image)));
/// assert!(!is_bytes(Some(Kind::Page)));
/// assert!(!is_bytes(None));
/// ```
#[must_use]
pub const fn is_bytes(kind: Option<Kind>) -> bool {
    matches!(kind, Some(Kind::Image | Kind::File))
}

/// The type of each image, by its extension.
pub const IMAGE_TYPES: [(&str, &str); 5] =
    [(".png", "image/png"), (".jpg", "image/jpeg"), (".jpeg", "image/jpeg"), (".gif", "image/gif"), (".webp", "image/webp")];

/// What a file is, for the program that opens it after the download, by its extension.
pub const FILE_TYPES: [(&str, &str); 10] = [
    (".pdf", "application/pdf"),
    (".docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
    (".xlsx", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
    (".pptx", "application/vnd.openxmlformats-officedocument.presentationml.presentation"),
    (".odt", "application/vnd.oasis.opendocument.text"),
    (".ods", "application/vnd.oasis.opendocument.spreadsheet"),
    (".odp", "application/vnd.oasis.opendocument.presentation"),
    (".csv", "text/csv"),
    (".txt", "text/plain"),
    (".zip", "application/zip"),
];

/// The type of an image with this extension, as [`extension_of`] gives it.
///
/// ```
/// use lonely_wiki_core::image_type;
/// assert_eq!(image_type(".jpg"), Some("image/jpeg"));
/// assert_eq!(image_type(".pdf"), None);
/// ```
#[must_use]
pub fn image_type(extension: &str) -> Option<&'static str> {
    IMAGE_TYPES.iter().find(|(one, _)| *one == extension).map(|(_, kind)| *kind)
}

/// The type of a file with this extension, as [`extension_of`] gives it.
///
/// ```
/// use lonely_wiki_core::file_type;
/// assert_eq!(file_type(".csv"), Some("text/csv"));
/// ```
#[must_use]
pub fn file_type(extension: &str) -> Option<&'static str> {
    FILE_TYPES.iter().find(|(one, _)| *one == extension).map(|(_, kind)| *kind)
}

/// The last part of a path: what comes after its last `/`.
fn file_name(path: &str) -> &str {
    path.rfind('/').map_or(path, |slash| &path[slash + 1..])
}

/// The extension of a path, in lower case and with its dot, or the empty text. The XML spelling
/// of a story has an extension of two parts.
///
/// ```
/// use lonely_wiki_core::extension_of;
/// assert_eq!(extension_of("stories/Pay.LCL.XML"), ".lcl.xml");
/// assert_eq!(extension_of("a/b.PNG"), ".png");
/// assert_eq!(extension_of("a/.hidden"), "");
/// ```
#[must_use]
pub fn extension_of(path: &str) -> String {
    let name = file_name(path);
    if len16(name) > ".lcl.xml".len() && name.to_lowercase().ends_with(".lcl.xml") {
        return ".lcl.xml".to_owned();
    }
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[dot..].to_lowercase(),
        _ => String::new(),
    }
}

/// The kind of a path, or nothing when no kind has its extension.
///
/// ```
/// use lonely_wiki_core::{Kind, kind_of};
/// assert_eq!(kind_of("a/b.lcl.xml"), Some(Kind::LonelyChart));
/// assert_eq!(kind_of("b.xml"), None);
/// ```
#[must_use]
pub fn kind_of(path: &str) -> Option<Kind> {
    let extension = extension_of(path);
    KINDS.iter().find(|info| info.extensions.contains(&extension.as_str())).map(|info| info.kind)
}

/// The name of a path without its folder and its extension.
///
/// ```
/// use lonely_wiki_core::name_of;
/// assert_eq!(name_of("rules/Fees 2026.pdf"), "Fees 2026");
/// ```
#[must_use]
pub fn name_of(path: &str) -> String {
    let name = file_name(path);
    let extension = extension_of(path);
    if extension.is_empty() {
        return name.to_owned();
    }
    // The TypeScript cuts as many UTF-16 units as the extension has once it is in lower case.
    slice16(name, 0, len16(name).saturating_sub(len16(&extension)))
}

/// The folder of a path, without the `/` at its end, or the empty text at the root.
///
/// ```
/// use lonely_wiki_core::folder_of;
/// assert_eq!(folder_of("a/b/c.md"), "a/b");
/// assert_eq!(folder_of("c.md"), "");
/// ```
#[must_use]
pub fn folder_of(path: &str) -> &str {
    path.rfind('/').map_or("", |slash| &path[..slash])
}
