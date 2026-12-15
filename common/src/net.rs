use std::io::Write as _;
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{bail, Context, Result};

const MAX_BYTES: &str = "64M";

#[derive(Clone, Debug)]
pub struct Http {
    user_agent: String,
    timeout: Duration,
}

impl Http {
    pub fn new(user_agent: impl Into<String>) -> Self {
        Self { user_agent: user_agent.into(), timeout: Duration::from_secs(90) }
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn get(&self, url: &str) -> Result<Vec<u8>> {
        self.run(url, &[])
    }

    pub fn post(&self, url: &str, content_type: &str, body: &str) -> Result<Vec<u8>> {
        self.run(url, &[("header", &format!("Content-Type: {content_type}")), ("data-binary", body)])
    }

    fn config(&self, url: &str, extra: &[(&str, &str)]) -> String {
        let mut cfg = format!(
            "silent\nshow-error\nfail-with-body\ncompressed\nmax-time = {}\nmax-filesize = {MAX_BYTES}\n",
            self.timeout.as_secs().max(1)
        );
        for (key, value) in [("url", url), ("user-agent", self.user_agent.as_str())].iter().chain(extra) {
            cfg.push_str(&format!("{key} = {}\n", quote(value)));
        }
        cfg
    }

    fn run(&self, url: &str, extra: &[(&str, &str)]) -> Result<Vec<u8>> {
        let mut child = curl()
            .args(["--config", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("could not start curl")?;
        child
            .stdin
            .take()
            .context("open the curl input")?
            .write_all(self.config(url, extra).as_bytes())
            .context("write to curl")?;
        let out = child.wait_with_output().context("wait for curl")?;
        if !out.status.success() {
            let body = String::from_utf8_lossy(&out.stdout);
            let body = body.trim();
            let err = String::from_utf8_lossy(&out.stderr);
            if body.is_empty() {
                bail!("{}", err.trim());
            }
            bail!("{}: {}", err.trim(), body.chars().take(200).collect::<String>());
        }
        Ok(out.stdout)
    }
}

fn curl() -> Command {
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

fn quote(value: &str) -> String {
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

pub fn query(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect::<Vec<_>>().join("&")
}

pub fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_query_values() {
        assert_eq!(query(&[("a", "x y"), ("b", "c1091_s01")]), "a=x%20y&b=c1091_s01");
        assert_eq!(encode("Hà Nội"), "H%C3%A0%20N%E1%BB%99i");
    }

    #[test]
    fn keeps_the_url_and_body_out_of_the_command_line() {
        let cfg = Http::new("t").config("https://x/y", &[("data-binary", "{\"a\":\"b\\c\nd\"}")]);
        assert!(cfg.contains("url = \"https://x/y\"\n"));
        assert!(cfg.contains(r#"data-binary = "{\"a\":\"b\\c\nd\"}""#));
        assert!(cfg.contains("max-time = 90\n"));
    }
}
