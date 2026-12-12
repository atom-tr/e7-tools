use std::io::IsTerminal;

pub const AUTHOR: &str = "atomtr";
pub const URL: &str = "https://atomtr.dev";
pub const WORDING: &str = "Made by atomtr — https://atomtr.dev";

pub fn oneline() -> &'static str {
    include_str!("../assets/credit/oneline.txt").trim_end()
}

pub const FACE_60: &str = include_str!("../assets/credit/face-60.txt");

pub fn block() -> String {
    if std::io::stdout().is_terminal() {
        format!("{}\n{WORDING}", FACE_60.trim_end())
    } else {
        format!("{}\n{WORDING}", oneline())
    }
}

pub fn long_version(version: &str) -> &'static str {
    Box::leak(format!("{version}\n\n{}", block()).into_boxed_str())
}

pub fn print_run_line(tool: &str, version: &str) {
    say!("{tool} {version}   {}", oneline());
}
