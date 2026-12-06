use super::model::Formats;
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Privacy {
    pub consent: bool,
    pub paused: bool,
    pub private: bool,
    pub excluded_apps: Vec<String>,
}

impl Privacy {
    pub fn active(&self) -> bool {
        self.consent && !self.paused && !self.private
    }

    pub fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let output = serde_json::to_vec(self).map_err(io::Error::other)?;
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, output)?;
        fs::rename(temporary, path)
    }

    pub fn excludes_source(&self, source: Option<&str>) -> bool {
        let Some(source) = source else {
            return false;
        };
        let source = source.to_ascii_lowercase();
        let executable = source.trim_end_matches(".exe");
        [
            "keepass",
            "1password",
            "bitwarden",
            "lastpass",
            "dashlane",
            "credentialui",
            "enpass",
        ]
        .iter()
        .any(|name| executable.contains(name))
            || self.excluded_apps.iter().any(|name| {
                name.eq_ignore_ascii_case(executable) || name.eq_ignore_ascii_case(&source)
            })
    }
}

pub fn contains_secret(formats: &Formats) -> bool {
    formats.text.as_deref().is_some_and(sensitive)
        || formats.files.iter().any(|path| sensitive(path))
}

fn sensitive(value: &str) -> bool {
    let trimmed = value.trim();
    if (4..=8).contains(&trimmed.len()) && trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return true;
    }
    trimmed.lines().any(|line| {
        let lower = line.trim().to_ascii_lowercase();
        lower.contains("private key-----")
            || [
                "password",
                "passwd",
                "secret",
                "api_key",
                "api-key",
                "access_token",
                "otp",
            ]
            .iter()
            .any(|name| {
                lower
                    .strip_prefix(name)
                    .is_some_and(|tail| tail.trim_start().starts_with([':', '=']))
            })
            || line.split_ascii_whitespace().any(|word| {
                let word = word
                    .trim_matches(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_' && ch != '-');
                (word.starts_with("eyJ") && word.split('.').count() == 3)
                    || (word.len() >= 18
                        && ["AKIA", "ASIA", "ghp_", "github_pat_", "sk-", "xoxb-"]
                            .iter()
                            .any(|prefix| word.starts_with(prefix)))
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::model::{Kind, TEXT_LIMIT};

    #[test]
    fn privacy_filters_otp_credentials_and_blocked_sources() {
        let privacy = Privacy {
            excluded_apps: vec!["vault.exe".into()],
            ..Privacy::default()
        };
        assert!(!privacy.active());
        assert!(privacy.excludes_source(Some("KeePassXC.exe")));
        assert!(privacy.excludes_source(Some("VAULT.EXE")));
        for value in [
            "837281",
            "api_key = synthetic-value",
            "eyJtest.fake.sig",
            "-----BEGIN TEST PRIVATE KEY-----",
        ] {
            assert!(contains_secret(&Formats {
                text: Some(value.into()),
                ..Formats::default()
            }));
        }
        assert!(!contains_secret(&Formats {
            text: Some("Đây là nội dung kiểm thử".into()),
            ..Formats::default()
        }));
    }

    #[test]
    fn classifies_text_and_applies_size_limit() {
        for (value, kind) in [
            ("https://example.test/page", Kind::Link),
            ("git status", Kind::Terminal),
            ("const x = 1;", Kind::Code),
            ("Summarize this text", Kind::Prompt),
        ] {
            assert_eq!(
                Formats {
                    text: Some(value.into()),
                    ..Formats::default()
                }
                .classify(),
                kind
            );
        }
        assert!(!Formats {
            text: Some("x".repeat(TEXT_LIMIT + 1)),
            ..Formats::default()
        }
        .within_limits());
    }
}
