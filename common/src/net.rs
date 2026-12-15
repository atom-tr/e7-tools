use std::io::Write as _;
use std::process::{Command, Output, Stdio};

use anyhow::{bail, Context, Result};

const MAX_TIME: &str = "90";
const MAX_BYTES: &str = "64M";

#[derive(Clone, Debug)]
pub struct Http {
    user_agent: String,
}

impl Http {
    pub fn new(user_agent: impl Into<String>) -> Self {
        Self { user_agent: user_agent.into() }
    }

    fn curl(&self) -> Command {
        let exe = if cfg!(windows) { r"C:\Windows\System32\curl.exe" } else { "curl" };
        let mut cmd = Command::new(exe);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd.args(["-sS", "--fail", "--compressed", "--max-time", MAX_TIME, "--max-filesize", MAX_BYTES]);
        cmd.args(["-A", &self.user_agent]);
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd
    }

    pub fn get(&self, url: &str) -> Result<Vec<u8>> {
        let mut cmd = self.curl();
        cmd.arg(url);
        check(url, cmd.output().context("run curl")?)
    }

    pub fn post(&self, url: &str, content_type: &str, body: &[u8]) -> Result<Vec<u8>> {
        let mut cmd = self.curl();
        cmd.args(["-X", "POST", "-H", &format!("Content-Type: {content_type}"), "--data-binary", "@-", url]);
        cmd.stdin(Stdio::piped());
        let mut child = cmd.spawn().context("run curl")?;
        child.stdin.take().context("open the curl input")?.write_all(body).context("send the request body")?;
        check(url, child.wait_with_output().context("run curl")?)
    }
}

fn check(url: &str, out: Output) -> Result<Vec<u8>> {
    if !out.status.success() {
        bail!("{url}: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(out.stdout)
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
}
