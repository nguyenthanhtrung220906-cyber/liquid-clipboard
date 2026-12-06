use serde::{Deserialize, Serialize};

pub const TEXT_LIMIT: usize = 8 * 1024 * 1024;
pub const BITMAP_LIMIT: usize = 20 * 1024 * 1024;
pub const FILE_LIMIT: usize = 200;
pub const FILE_BYTES_LIMIT: usize = 1024 * 1024;
pub const RECORD_LIMIT: u64 = (TEXT_LIMIT + BITMAP_LIMIT + FILE_BYTES_LIMIT + 65536) as u64;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Kind {
    Prompt,
    Terminal,
    Code,
    Link,
    Text,
    Images,
    Files,
}

#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Formats {
    pub text: Option<String>,
    pub dib: Option<Vec<u8>>,
    pub dib_v5: bool,
    pub files: Vec<String>,
}

impl Formats {
    pub fn is_empty(&self) -> bool {
        self.text.is_none() && self.dib.is_none() && self.files.is_empty()
    }

    pub fn within_limits(&self) -> bool {
        self.text
            .as_ref()
            .is_none_or(|text| text.len() <= TEXT_LIMIT)
            && self
                .dib
                .as_ref()
                .is_none_or(|dib| dib.len() <= BITMAP_LIMIT)
            && self.files.len() <= FILE_LIMIT
            && self.files.iter().map(String::len).sum::<usize>() <= FILE_BYTES_LIMIT
    }

    pub fn classify(&self) -> Kind {
        if !self.files.is_empty() {
            return Kind::Files;
        }
        if self.dib.is_some() {
            return Kind::Images;
        }
        let text = self.text.as_deref().unwrap_or_default().trim();
        let first = text.lines().next().unwrap_or_default();
        if (text.starts_with("https://") || text.starts_with("http://"))
            && !text.chars().any(char::is_whitespace)
        {
            return Kind::Link;
        }
        if [
            "cargo ",
            "git ",
            "npm ",
            "pnpm ",
            "winget ",
            "Get-ChildItem",
            "docker ",
            "cd ",
            "$ ",
        ]
        .iter()
        .any(|prefix| first.starts_with(prefix))
        {
            return Kind::Terminal;
        }
        if [
            "fn ",
            "function ",
            "const ",
            "import ",
            "class ",
            "def ",
            "SELECT ",
            "use ",
            "#include",
            "```",
        ]
        .iter()
        .any(|prefix| first.starts_with(prefix))
        {
            return Kind::Code;
        }
        let text = first.to_ascii_lowercase();
        if [
            "review ",
            "summarize ",
            "implement ",
            "explain ",
            "write ",
            "generate ",
        ]
        .iter()
        .any(|prefix| text.starts_with(prefix))
        {
            return Kind::Prompt;
        }
        Kind::Text
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StoredItem {
    pub formats: Formats,
    pub source: Option<String>,
    pub override_kind: Option<Kind>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemSummary {
    pub id: String,
    pub kind: Kind,
    pub content: String,
    pub source: String,
    pub created_at: i64,
    pub pinned: bool,
    pub files: Option<Vec<String>>,
}

impl StoredItem {
    pub fn kind(&self) -> Kind {
        self.override_kind
            .unwrap_or_else(|| self.formats.classify())
    }

    pub fn summary(self, id: i64, timestamp: i64, pinned: bool) -> ItemSummary {
        let kind = self.kind();
        let files = (!self.formats.files.is_empty()).then_some(self.formats.files);
        let content = match kind {
            Kind::Images => "Clipboard image".into(),
            Kind::Files => files
                .as_ref()
                .map(|paths| {
                    paths
                        .iter()
                        .take(3)
                        .map(|path| path.rsplit(['\\', '/']).next().unwrap_or(path))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default(),
            _ => self.formats.text.unwrap_or_default(),
        };
        ItemSummary {
            id: id.to_string(),
            kind,
            content,
            source: self.source.unwrap_or_else(|| "Unknown".into()),
            created_at: timestamp,
            pinned,
            files,
        }
    }
}
