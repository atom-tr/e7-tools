use std::io::Write as _;
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{bail, Context, Result};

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

fn curl_quote(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn curl_config(url: &str, body: &serde_json::Value) -> String {
    format!(
        "url = {}\nheader = \"Content-Type: application/json\"\nuser-agent = \"e7-tools\"\ndata-binary = {}\nwrite-out = \"\\n%{{http_code}}\"\n",
        curl_quote(url),
        curl_quote(&body.to_string())
    )
}

fn curl_command() -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let system =
            std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
        let inbox = system.join("System32").join("curl.exe");
        let mut cmd = Command::new(if inbox.is_file() { inbox } else { "curl.exe".into() });
        cmd.creation_flags(0x0800_0000);
        cmd
    }
    #[cfg(not(windows))]
    {
        Command::new("curl")
    }
}

fn post_json(url: &str, body: &serde_json::Value) -> Result<()> {
    let mut child = curl_command()
        .args(["-sS", "--max-time", &TIMEOUT.as_secs().to_string(), "--config", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("could not start curl")?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(curl_config(url, body).as_bytes()).context("write to curl")?;
    }
    let out = child.wait_with_output().context("wait for curl")?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let (response, code) = stdout.rsplit_once('\n').unwrap_or(("", stdout.as_ref()));
    let code: u16 = code.trim().parse().unwrap_or(0);
    if !out.status.success() || code == 0 {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    if !(200..300).contains(&code) {
        bail!("HTTP {code}: {}", clip(response.trim(), 200));
    }
    Ok(())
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
    fn curl_config_escapes_quotes_and_newlines() {
        let body = serde_json::json!({ "content": "a \"b\"\nc\\d" });
        let cfg = curl_config("https://x/y", &body);
        assert!(cfg.starts_with("url = \"https://x/y\"\n"));
        assert!(cfg.contains(r#"data-binary = "{\"content\":\"a \\\"b\\\"\\nc\\\\d\"}""#));
    }

    #[test]
    fn prefixes_app_name() {
        assert_eq!(Notifier::from_config(&CommonConfig::default(), "Auto Shop").message("hi"), "[Auto Shop] hi");
    }
}
