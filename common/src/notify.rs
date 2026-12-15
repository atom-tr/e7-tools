use std::time::Duration;

use anyhow::{bail, Result};

use crate::config::CommonConfig;

pub const ENV_DISCORD: &str = "E7_DISCORD_WEBHOOK";
pub const ENV_TELEGRAM_TOKEN: &str = "E7_TELEGRAM_TOKEN";
pub const ENV_TELEGRAM_CHAT: &str = "E7_TELEGRAM_CHAT_ID";

const DISCORD_LIMIT: usize = 1900;
const TELEGRAM_LIMIT: usize = 4000;
const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, Default)]
pub struct Notifier {
    app: String,
    discord: String,
    telegram_token: String,
    telegram_chat: String,
}

fn setting(value: &str, env: &str) -> String {
    match std::env::var(env) {
        Ok(v) if !v.trim().is_empty() => v.trim().to_string(),
        _ => value.trim().to_string(),
    }
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push_str(" ...");
    out
}

impl Notifier {
    pub fn from_config(cfg: &CommonConfig, app: &str) -> Self {
        Self {
            app: app.to_string(),
            discord: setting(&cfg.discord_webhook, ENV_DISCORD),
            telegram_token: setting(&cfg.telegram_token, ENV_TELEGRAM_TOKEN),
            telegram_chat: setting(&cfg.telegram_chat_id, ENV_TELEGRAM_CHAT),
        }
    }

    pub fn check(&self) -> Result<()> {
        if !self.discord.is_empty() && !self.discord.starts_with("https://") {
            bail!("the Discord webhook must be an https:// URL");
        }
        if self.telegram_token.is_empty() != self.telegram_chat.is_empty() {
            bail!("Telegram needs both the bot token and the chat id");
        }
        if self.telegram_token.contains(['/', ' ', '?', '#']) {
            bail!("the Telegram bot token has unexpected characters");
        }
        Ok(())
    }

    pub fn enabled(&self) -> bool {
        !self.discord.is_empty() || !self.telegram_token.is_empty()
    }

    fn message(&self, text: &str) -> String {
        if self.app.is_empty() {
            text.to_string()
        } else {
            format!("[{}] {text}", self.app)
        }
    }

    pub fn send_blocking(&self, text: &str) -> Result<()> {
        let text = self.message(text);
        let mut errors = Vec::new();
        if !self.discord.is_empty() {
            let body = serde_json::json!({ "content": clip(&text, DISCORD_LIMIT) });
            if let Err(e) = post_json(&self.discord, &body) {
                errors.push(format!("Discord: {e:#}"));
            }
        }
        if !self.telegram_token.is_empty() {
            let url = format!("https://api.telegram.org/bot{}/sendMessage", self.telegram_token);
            let body = serde_json::json!({ "chat_id": self.telegram_chat, "text": clip(&text, TELEGRAM_LIMIT) });
            if let Err(e) = post_json(&url, &body) {
                errors.push(format!("Telegram: {}", format!("{e:#}").replace(&self.telegram_token, "***")));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            bail!("notification failed: {}", errors.join("; "))
        }
    }

    pub fn send(&self, text: &str) {
        if !self.enabled() {
            return;
        }
        let me = self.clone();
        let text = text.to_string();
        std::thread::spawn(move || {
            if let Err(e) = me.send_blocking(&text) {
                say!("\n[notify] {e:#}");
            }
        });
    }

    pub fn send_and_wait(&self, text: &str) {
        if !self.enabled() {
            return;
        }
        if let Err(e) = self.send_blocking(text) {
            say!("[notify] {e:#}");
        }
    }

    pub fn job_ended(&self, result: &Result<()>, summary: &str) {
        let text = match result {
            Ok(()) if summary.is_empty() => return,
            Ok(()) => format!("Finished.\n{summary}"),
            Err(e) if summary.is_empty() => format!("Stopped because of an error: {e:#}"),
            Err(e) => format!("Stopped because of an error: {e:#}\n{summary}"),
        };
        self.send_and_wait(&text);
    }
}

fn post_json(url: &str, body: &serde_json::Value) -> Result<()> {
    crate::net::Http::new("e7-tools").timeout(TIMEOUT).post(url, "application/json", &body.to_string()).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(discord: &str, token: &str, chat: &str) -> CommonConfig {
        CommonConfig {
            discord_webhook: discord.into(),
            telegram_token: token.into(),
            telegram_chat_id: chat.into(),
            ..CommonConfig::default()
        }
    }

    #[test]
    fn empty_settings_are_valid_and_disabled() {
        let n = Notifier::from_config(&CommonConfig::default(), "x");
        n.check().unwrap();
        assert!(!n.enabled());
    }

    #[test]
    fn rejects_bad_settings() {
        assert!(Notifier::from_config(&cfg("http://example.com", "", ""), "").check().is_err());
        assert!(Notifier::from_config(&cfg("", "123:abc", ""), "").check().is_err());
        assert!(Notifier::from_config(&cfg("", "12/3", "5"), "").check().is_err());
        let ok = Notifier::from_config(&cfg("https://discord.com/api/webhooks/1/a", "123:abc", "-100"), "");
        ok.check().unwrap();
        assert!(ok.enabled());
    }

    #[test]
    fn clips_long_text() {
        assert_eq!(clip("abc", 5), "abc");
        assert_eq!(clip("abcdef", 3), "abc ...");
    }

    #[test]
    fn prefixes_app_name() {
        assert_eq!(Notifier::from_config(&CommonConfig::default(), "Auto Shop").message("hi"), "[Auto Shop] hi");
    }
}
