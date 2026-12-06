use super::model::Formats;
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Privacy {
    pub consent: bool,
    pub paused: bool,
    pub private: bool,
    pub excluded_apps: Vec<String>,
    pub retention_count: u32,
    pub retention_days: u32,
    pub retention_mb: u32,
    pub notifications: bool,
}

impl Default for Privacy {
    fn default() -> Self {
        Self {
            consent: false,
            paused: false,
            private: false,
            excluded_apps: Vec::new(),
            retention_count: 1000,
            retention_days: 30,
            retention_mb: 256,
            notifications: false,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrivacyUpdate {
    pub excluded_apps: Vec<String>,
    pub retention_count: u32,
    pub retention_days: u32,
    pub retention_mb: u32,
    pub notifications: bool,
}

impl Privacy {
    pub fn active(&self) -> bool {
        self.consent && !self.paused && !self.private
    }

    pub fn load(path: &Path) -> Self {
        let loaded: Self = fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let mut validated = Self {
            consent: loaded.consent,
            paused: loaded.paused,
            private: loaded.private,
            ..Self::default()
        };
        let _ = validated.update(PrivacyUpdate {
            excluded_apps: loaded.excluded_apps,
            retention_count: loaded.retention_count,
            retention_days: loaded.retention_days,
            retention_mb: loaded.retention_mb,
            notifications: loaded.notifications,
        });
        validated
    }

    pub fn update(&mut self, update: PrivacyUpdate) -> Result<(), &'static str> {
        if !(1..=5000).contains(&update.retention_count)
            || !(1..=365).contains(&update.retention_days)
            || !(16..=256).contains(&update.retention_mb)
        {
            return Err("Retention must be 1–5000 items, 1–365 days, and 16–256 MiB.");
        }
        if update.excluded_apps.len() > 100
            || update.excluded_apps.iter().any(|name| {
                name.trim().is_empty()
                    || name.len() > 128
                    || name
                        .chars()
                        .any(|ch| ch.is_control() || matches!(ch, '\\' | '/' | ':'))
            })
        {
            return Err("Enter up to 100 executable names without paths.");
        }
        self.excluded_apps = update
            .excluded_apps
            .into_iter()
            .map(|name| name.trim().to_owned())
            .collect();
        self.retention_count = update.retention_count;
        self.retention_days = update.retention_days;
        self.retention_mb = update.retention_mb;
        self.notifications = update.notifications;
        Ok(())
    }

    pub fn limits(&self) -> super::store::Limits {
        super::store::Limits {
            count: self.retention_count,
            days: self.retention_days,
            bytes: u64::from(self.retention_mb) * 1024 * 1024,
        }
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
