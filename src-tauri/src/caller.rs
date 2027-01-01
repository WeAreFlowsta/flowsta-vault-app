//! Which program is behind a request from the `flowsta` tool.
//!
//! The tool is one program for everybody, so its own path says nothing. The
//! Vault finds the process at the other end of the connection, as it does
//! for the account check (`peer_owner.rs`), and goes up through what started
//! it, past shells and launchers, to the first program with a name of its
//! own. That is the "Runs from" line the person reads.
//!
//! It is found out, not proven: a program can arrange to be started by
//! another. Where it cannot be told, nothing is shown and nothing refused.

/// One process, as the system names it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Process {
    pub parent: u32,
    /// The file it runs.
    pub path: String,
    /// What it was started with, the program's own name first. Empty where
    /// the system does not say.
    pub args: Vec<String>,
}

/// How many steps up are looked at.
const STEPS: usize = 12;

/// Programs that only start others.
const LAUNCHERS: &[&str] = &[
    "sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh", "csh", "nu", "elvish", "busybox", "cmd", "powershell", "pwsh", "env", "sudo", "doas", "nice", "timeout", "xargs", "time", "nohup", "setsid", "stdbuf", "script", "conhost", "npx", "npm", "bunx", "pnpm",
];

/// Those of them that run a script of the person's own.
const SHELLS: &[&str] = &["sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh", "csh", "nu", "elvish", "pwsh", "powershell"];

/// What a script is started from, by hand or on a timer: the script is the
/// program then, wherever it was started. Past anything else (an AI that
/// runs scripts it wrote) the one that runs it is.
const STARTED_FROM: &[&str] = &[
    "gnome-terminal-server", "gnome-terminal", "ptyxis", "ptyxis-agent", "kgx", "konsole", "xterm", "alacritty", "kitty", "wezterm-gui", "wezterm-mux-server", "ghostty", "foot", "tilix", "terminator", "xfce4-terminal", "iterm2", "terminal", "warp", "windowsterminal", "explorer",
    "tmux", "screen", "login", "sshd", "sshd-session", "cron", "crond", "systemd", "launchd", "init",
];

/// Programs that run a script: the script is the program.
const RUNNERS: &[&str] = &["node", "deno", "bun", "python", "python2", "python3", "ruby", "perl"];

fn file_name(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path).to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name).to_string();
    // "python3.12" is python3.
    match name.split_once('.') {
        Some((first, rest)) if rest.chars().all(|c| c.is_ascii_digit() || c == '.') => first.to_string(),
        _ => name,
    }
}

/// The script a runner runs, where its arguments say: the first one that is
/// a path and not a choice. None when it was given code to run instead of a
/// file: what follows is not a path, whatever it looks like.
fn script(process: &Process, shell: bool) -> Option<&str> {
    for arg in process.args.iter().skip(1).map(String::as_str) {
        let Some(choice) = arg.strip_prefix('-') else { return Some(arg).filter(|arg| arg.contains(['/', '\\'])) };
        let code = match choice.strip_prefix('-') {
            Some(long) => ["eval", "print", "command"].iter().any(|word| long == *word || long.starts_with(&format!("{word}="))),
            // Joined choices ("-lc") end with the one that takes the code. "-e" in a shell is another choice.
            None if shell => choice.ends_with('c') || choice.eq_ignore_ascii_case("command"),
            None => choice.ends_with(['c', 'e', 'm', 'p']),
        };
        if code {
            return None;
        }
    }
    None
}

/// The program behind the tool: up from the tool's own process, past what
/// only starts others. `look` says what the system knows of a process.
pub fn behind(tool: u32, look: &dyn Fn(u32) -> Option<Process>) -> Option<String> {
    let mut at = look(tool)?.parent;
    let mut own_script = None;
    for _ in 0..STEPS {
        let Some(process) = (at > 1).then(|| look(at)).flatten() else { break };
        let name = file_name(&process.path);
        if RUNNERS.contains(&name.as_str()) {
            return Some(script(&process, false).unwrap_or(&process.path).to_string());
        }
        if STARTED_FROM.contains(&name.as_str()) && own_script.is_some() {
            break;
        }
        if !LAUNCHERS.contains(&name.as_str()) && !process.path.is_empty() {
            return Some(process.path);
        }
        if SHELLS.contains(&name.as_str()) {
            own_script = script(&process, true).map(String::from).or(own_script);
        }
        at = process.parent;
    }
    own_script
}

/// What people read the web with, by the whole name of the file that makes
/// the connection: the browser itself, or the helper it does that with. The
/// endings a system or a channel adds are taken off first ([`plain_name`]).
const BROWSERS: &[&str] = &[
    "firefox", "firefox developer edition", "chrome", "google chrome", "google chrome for testing", "chromium", "chromium-browser", "brave", "brave browser", "brave-browser", "msedge", "microsoft edge", "msedgewebview2", "vivaldi", "opera", "opera gx", "safari", "librewolf", "waterfox", "floorp", "mullvadbrowser", "mullvad browser", "tor browser", "duckduckgo", "epiphany", "falkon", "konqueror", "qtwebengineprocess", "qutebrowser",
    "thorium", "thorium-browser", "palemoon", "seamonkey", "yandex", "yandex_browser", "iridium", "cromite", "iexplore", "zen", "arc", "dia", "comet", "helium", "orion", "orion rc", "ladybird", "midori", "whale", "naver whale", "avastbrowser", "avgbrowser", "avast secure browser", "avg secure browser", "ccleanerbrowser", "chatgpt atlas", "webkitnetworkprocess",
];

/// Two browsers call their program only "browser"; the folder says whose it is.
const CALLED_BROWSER_IN: &[&str] = &["yandex", "arc.app"];

/// The name of a browser's file without what a system, a channel or a
/// package adds to it: "Google Chrome Helper (Renderer)", "firefox-esr",
/// "vivaldi-bin", ".firefox-wrapped".
fn plain_name(path: &str) -> String {
    let mut name = file_name(path);
    if let Some(rest) = name.strip_prefix('.') {
        name = rest.to_string();
    }
    loop {
        let before = name.len();
        if name.ends_with(')') {
            if let Some(at) = name.rfind(" (") {
                name.truncate(at);
            }
        }
        for end in [" helper", " beta", " dev", " canary", " nightly", "-wrapped", ".real", "-bin", "-esr", "-beta", "-dev", "-nightly", "-stable", "-unstable"] {
            if let Some(rest) = name.strip_suffix(end) {
                name = rest.to_string();
            }
        }
        if name.len() == before {
            return name;
        }
    }
}

/// Whether this process can be the one a web page's request comes from.
///
/// A file can be given any name, and any program can start a real browser.
/// This is not a wall against a program that sets out to deceive: it tells
/// what people browse with from everything else that talks to the Vault.
pub fn is_browser(process: &Process) -> bool {
    // A browser written as a script is that script.
    let path = if RUNNERS.contains(&file_name(&process.path).as_str()) { script(process, false).unwrap_or(&process.path) } else { process.path.as_str() };
    let name = plain_name(path);
    if name == "browser" {
        let path = path.to_ascii_lowercase();
        return CALLED_BROWSER_IN.iter().any(|folder| path.contains(folder));
    }
    BROWSERS.contains(&name.as_str()) || name.starts_with("com.apple.webkit.")
}

/// What a browser is started with when a program works it instead of a person.
const WORKED_BY_A_PROGRAM: &[&str] = &["remote-debugging-port", "remote-debugging-pipe", "headless", "enable-automation", "marionette"];

/// Whether a program works this browser: it was started so, or what started
/// it, as long as that is the same browser, was. Windows does not say what a
/// program was started with.
fn is_worked_by_a_program(process: &Process, look: &dyn Fn(u32) -> Option<Process>) -> bool {
    let mut at = process.clone();
    for _ in 0..STEPS {
        let so = at.args.iter().skip(1).filter_map(|arg| arg.strip_prefix('-')).any(|arg| {
            let arg = arg.trim_start_matches('-');
            WORKED_BY_A_PROGRAM.contains(&arg.split('=').next().unwrap_or(arg))
        });
        if so {
            return true;
        }
        match (at.parent > 1).then(|| look(at.parent)).flatten() {
            Some(parent) if is_browser(&parent) => at = parent,
            _ => return false,
        }
    }
    false
}

/// Whether a browser is at the other end of a connection. Only a browser
/// keeps a page from naming another site than its own; any other program
/// writes what it likes. A browser that a program works counts as that
/// program. None where the process cannot be told.
pub fn connection_is_a_browsers(peer_port: u16, local_port: u16) -> Option<bool> {
    let process = platform::look(platform::client(peer_port, local_port)?)?;
    (!process.path.is_empty()).then(|| is_browser(&process) && !is_worked_by_a_program(&process, &platform::look))
}

/// The longest place that is shown.
const SHOWN_MAX: usize = 200;

/// A path as the person reads it: their own folder is "~", one line, and
/// nothing in it that hides or turns text around.
pub fn shown(path: &str, home: Option<&str>) -> String {
    let path: String = path.chars().filter(|c| !crate::programs::hides(*c)).take(SHOWN_MAX).collect();
    let path = path.as_str();
    match home.filter(|home| home.len() > 1).and_then(|home| path.strip_prefix(home.trim_end_matches(['/', '\\']))) {
        Some(rest) if rest.starts_with(['/', '\\']) => format!("~{rest}"),
        _ => path.to_string(),
    }
}

/// The program behind a connection to the Vault, as a path to read.
pub fn of_connection(peer_port: u16, local_port: u16) -> Option<String> {
    let tool = platform::client(peer_port, local_port)?;
    let path = behind(tool, &platform::look)?;
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).ok();
    Some(shown(&path, home.as_deref()))
}

#[cfg(target_os = "linux")]
mod platform {
    use super::Process;

    pub fn client(peer_port: u16, local_port: u16) -> Option<u32> {
        let inode = ["/proc/net/tcp", "/proc/net/tcp6"]
            .iter()
            .filter_map(|file| std::fs::read_to_string(file).ok())
            .find_map(|text| super::inode_of(&text, peer_port, local_port))?;
        let socket = format!("socket:[{inode}]");
        // This account's processes only: another's are not readable, and a
        // connection from one never comes this far.
        std::fs::read_dir("/proc").ok()?.flatten().find_map(|entry| {
            let pid: u32 = entry.file_name().to_str()?.parse().ok()?;
            let holds = std::fs::read_dir(entry.path().join("fd")).ok()?.flatten().any(|fd| std::fs::read_link(fd.path()).is_ok_and(|to| to.to_str() == Some(socket.as_str())));
            holds.then_some(pid)
        })
    }

    pub fn look(pid: u32) -> Option<Process> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let args = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        let args: Vec<String> = args.split(|b| *b == 0).filter(|arg| !arg.is_empty()).map(|arg| String::from_utf8_lossy(arg).to_string()).collect();
        let path = std::fs::read_link(format!("/proc/{pid}/exe")).map(|path| path.to_string_lossy().trim_end_matches(" (deleted)").to_string()).unwrap_or_default();
        Some(Process { parent: super::parent_in_stat(&stat)?, path, args })
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::Process;
    use std::io::Read;
    use std::time::{Duration, Instant};

    /// What a system tool prints, or nothing when it takes over two seconds.
    fn said(program: &str, args: &[&str]) -> Option<String> {
        let mut child = std::process::Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()?;
        let until = Instant::now() + Duration::from_secs(2);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(10)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        }
        let mut out = String::new();
        child.stdout.take()?.read_to_string(&mut out).ok()?;
        Some(out)
    }

    pub fn client(peer_port: u16, _local_port: u16) -> Option<u32> {
        let out = said("/usr/sbin/lsof", &["-nP", "-w", &format!("-iTCP:{peer_port}"), "-Fpn"])?;
        super::pid_in_lsof(&out, peer_port, std::process::id())
    }

    /// The file a process runs, from the system itself: what `ps` prints is
    /// what the process was started as, which its starter chooses.
    fn file_of(pid: u32) -> Option<String> {
        let mut text = [0u8; 4096];
        // SAFETY: the buffer's size is given; the call writes at most that
        // and says how much.
        let written = unsafe { libc::proc_pidpath(pid as libc::c_int, text.as_mut_ptr().cast(), text.len() as u32) };
        (written > 0).then(|| String::from_utf8_lossy(&text[..written as usize]).to_string())
    }

    pub fn look(pid: u32) -> Option<Process> {
        let of = pid.to_string();
        let line = said("/bin/ps", &["-o", "ppid=,comm=", "-p", &of])?;
        let (parent, named) = super::parent_and_path(&line)?;
        let path = file_of(pid).unwrap_or(named);
        let args = said("/bin/ps", &["-o", "args=", "-p", &of]).unwrap_or_default();
        Some(Process { parent, path, args: args.split_whitespace().map(String::from).collect() })
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::Process;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};

    pub fn client(peer_port: u16, local_port: u16) -> Option<u32> {
        crate::peer_owner::owning_pid(peer_port, local_port)
    }

    fn path_of(pid: u32) -> Option<String> {
        // SAFETY: the handle is checked and closed; the buffer's size is
        // given and the call writes at most that and says how much.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut text = [0u16; 1024];
            let mut size = text.len() as u32;
            let read = QueryFullProcessImageNameW(process, 0, text.as_mut_ptr(), &mut size);
            CloseHandle(process);
            (read != 0).then(|| String::from_utf16_lossy(&text[..size as usize]))
        }
    }

    pub fn look(pid: u32) -> Option<Process> {
        // SAFETY: the snapshot handle is checked and closed, and the entry
        // says its own size as the call asks.
        unsafe {
            let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if all == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut found = None;
            let mut more = Process32FirstW(all, &mut entry);
            while more != 0 {
                if entry.th32ProcessID == pid {
                    let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
                    let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                    found = Some(Process { parent: entry.th32ParentProcessID, path: path_of(pid).unwrap_or(name), args: Vec::new() });
                    break;
                }
                more = Process32NextW(all, &mut entry);
            }
            CloseHandle(all);
            found
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod platform {
    pub fn client(_peer_port: u16, _local_port: u16) -> Option<u32> {
        None
    }
    pub fn look(_pid: u32) -> Option<super::Process> {
        None
    }
}

// ── What the systems print (read here so it is tested everywhere) ───────

/// The socket of the CLIENT end of a connection, in /proc/net/tcp(6).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn inode_of(text: &str, peer_port: u16, local_port: u16) -> Option<u64> {
    let port = |address: &str| address.rsplit(':').next().and_then(|p| u16::from_str_radix(p, 16).ok());
    text.lines().skip(1).find_map(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        (words.len() > 9 && port(words[1]) == Some(peer_port) && port(words[2]) == Some(local_port)).then(|| words[9].parse().ok())?
    })
}

/// The parent in /proc/<pid>/stat: the second word after the name, which is
/// in brackets and may hold anything.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parent_in_stat(stat: &str) -> Option<u32> {
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

/// The process at the CLIENT end, in `lsof -Fpn`: never our own.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn pid_in_lsof(text: &str, peer_port: u16, ours: u32) -> Option<u32> {
    let mut pid = None;
    let from = format!(":{peer_port}->");
    for line in text.lines() {
        if let Some(number) = line.strip_prefix('p') {
            pid = number.parse().ok();
        } else if let Some(name) = line.strip_prefix('n') {
            if pid != Some(ours) && name.find("->").is_some_and(|at| name[..at + 2].ends_with(&from)) {
                return pid;
            }
        }
    }
    None
}

/// "  812 /Applications/Some App.app/Contents/MacOS/app", as `ps` prints it.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn parent_and_path(line: &str) -> Option<(u32, String)> {
    let (parent, path) = line.trim().split_once(char::is_whitespace)?;
    Some((parent.parse().ok()?, path.trim().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(all: &[(u32, u32, &str, &[&str])]) -> impl Fn(u32) -> Option<Process> {
        let all: Vec<(u32, Process)> = all.iter().map(|(pid, parent, path, args)| (*pid, Process { parent: *parent, path: path.to_string(), args: args.iter().map(|a| a.to_string()).collect() })).collect();
        move |pid| all.iter().find(|(p, _)| *p == pid).map(|(_, process)| process.clone())
    }

    #[test]
    fn the_program_behind_is_the_first_that_is_not_a_shell() {
        let look = tree(&[
            (10, 9, "/usr/bin/flowsta", &["flowsta", "team", "list"]),
            (9, 8, "/usr/bin/bash", &["bash", "-c", "flowsta team list"]),
            (8, 7, "/home/ada/.local/bin/claude", &["claude"]),
            (7, 1, "/usr/bin/gnome-terminal-server", &[]),
        ]);
        assert_eq!(behind(10, &look).as_deref(), Some("/home/ada/.local/bin/claude"));
    }

    #[test]
    fn a_script_is_named_and_not_what_runs_it() {
        let run = |args: &'static [&'static str]| behind(10, &tree(&[(10, 9, "/usr/bin/flowsta", &[]), (9, 1, "/usr/bin/node", args)]));
        assert_eq!(run(&["node", "--no-warnings", "/opt/ai/cli.js", "chat"]).as_deref(), Some("/opt/ai/cli.js"));
        // A program that renamed itself, or a word that is not a path.
        assert_eq!(run(&["claude"]).as_deref(), Some("/usr/bin/node"));
        assert_eq!(run(&["node", "cli.js"]).as_deref(), Some("/usr/bin/node"));
        let python = tree(&[(10, 9, "/usr/bin/flowsta", &[]), (9, 1, "/usr/bin/python3.12", &["python3", "/opt/ai/agent.py"])]);
        assert_eq!(behind(10, &python).as_deref(), Some("/opt/ai/agent.py"));
        let windows = tree(&[(10, 9, "C:\\bin\\flowsta.exe", &[]), (9, 8, "C:\\Windows\\System32\\cmd.exe", &[]), (8, 4, "C:\\Apps\\Claude\\claude.exe", &[])]);
        assert_eq!(behind(10, &windows).as_deref(), Some("C:\\Apps\\Claude\\claude.exe"));
    }

    #[test]
    fn code_given_on_the_line_is_not_a_path() {
        let run = |path: &'static str, args: &'static [&'static str]| behind(10, &tree(&[(10, 9, "/usr/bin/flowsta", &[]), (9, 8, path, args), (8, 1, "/opt/ai/agent", &[])]));
        assert_eq!(run("/usr/bin/python3", &["python3", "-c", "open('/tmp/x')"]).as_deref(), Some("/usr/bin/python3"));
        assert_eq!(run("/usr/bin/python3", &["python3", "-Ic", "a/b"]).as_deref(), Some("/usr/bin/python3"));
        assert_eq!(run("/usr/bin/node", &["node", "--eval", "a/b"]).as_deref(), Some("/usr/bin/node"));
        assert_eq!(run("/usr/bin/bash", &["bash", "-lc", "/opt/x/run me"]).as_deref(), Some("/opt/ai/agent"));
    }

    #[test]
    fn a_persons_own_script_is_named_wherever_it_was_started() {
        let from = |last: &'static str| behind(10, &tree(&[(10, 9, "/usr/bin/flowsta", &[]), (9, 8, "/usr/bin/bash", &["bash", "-e", "/home/ada/release.sh"]), (8, 7, "/usr/bin/zsh", &["zsh"]), (7, 1, last, &[])]));
        assert_eq!(from("/usr/bin/konsole").as_deref(), Some("/home/ada/release.sh"));
        assert_eq!(from("/usr/sbin/cron").as_deref(), Some("/home/ada/release.sh"));
        // One an AI runs is the AI's.
        assert_eq!(from("/home/ada/.local/bin/claude").as_deref(), Some("/home/ada/.local/bin/claude"));
        // Started by hand with no script: where it was typed.
        let typed = tree(&[(10, 9, "/usr/bin/flowsta", &[]), (9, 8, "/usr/bin/bash", &["bash"]), (8, 1, "/usr/bin/konsole", &[])]);
        assert_eq!(behind(10, &typed).as_deref(), Some("/usr/bin/konsole"));
    }

    #[test]
    fn a_browser_is_told_from_another_program() {
        let browser = |path: &str| is_browser(&Process { parent: 1, path: path.into(), args: Vec::new() });
        for yes in [
            "/usr/lib/firefox/firefox",
            "/opt/google/chrome/chrome",
            "/app/brave/brave",
            "/System/Library/Frameworks/WebKit.framework/Versions/A/XPCServices/com.apple.WebKit.Networking.xpc/Contents/MacOS/com.apple.WebKit.Networking",
            "/Applications/Google Chrome.app/Contents/Frameworks/x/Google Chrome Helper.app/Contents/MacOS/Google Chrome Helper",
            "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
            "C:\\Program Files (x86)\\Microsoft\\EdgeWebView\\Application\\msedgewebview2.exe",
            "/usr/lib/x86_64-linux-gnu/webkitgtk-6.0/WebKitNetworkProcess",
            "/opt/zen/zen",
            "/opt/vivaldi/vivaldi-bin",
            "/usr/lib/firefox-esr/firefox-esr",
            "/home/ada/tor-browser/Browser/firefox.real",
            "/nix/store/x-firefox/lib/firefox/.firefox-wrapped",
            "/Applications/Google Chrome.app/Contents/Frameworks/x/Google Chrome Helper (Renderer).app/Contents/MacOS/Google Chrome Helper (Renderer)",
            "/Applications/Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary Helper",
            "/Applications/Opera GX.app/Contents/Frameworks/x/Opera GX Helper.app/Contents/MacOS/Opera GX Helper",
            "/Applications/Comet.app/Contents/Frameworks/x/Comet Helper.app/Contents/MacOS/Comet Helper",
            "/Applications/Arc.app/Contents/Frameworks/x/Browser Helper.app/Contents/MacOS/Browser Helper",
            "C:\\Users\\ada\\AppData\\Local\\Yandex\\YandexBrowser\\Application\\browser.exe",
        ] {
            assert!(browser(yes), "{yes}");
        }
        for no in ["/usr/bin/curl", "/usr/bin/python3.12", "/usr/bin/node", "/home/ada/.local/bin/claude", "/home/ada/firefox/agent", "/usr/bin/zenity", "/opt/operator", "/opt/knowledge", "/opt/brave-new-agent", "/opt/webkit-thing", "/opt/chrome-driver", "/opt/x/browser", "/opt/headless_shell"] {
            assert!(!browser(no), "{no}");
        }
    }

    /// An AI that opens a page in a browser of its own is not the person at theirs.
    #[test]
    fn a_browser_a_program_works_is_told_from_the_persons() {
        let worked = |args: &'static [&'static str]| {
            let look = tree(&[(10, 9, "/opt/google/chrome/chrome", &["chrome", "--type=utility"]), (9, 8, "/opt/google/chrome/chrome", args), (8, 1, "/usr/bin/node", &["node", "--headless"])]);
            is_worked_by_a_program(&look(10).unwrap(), &look)
        };
        assert!(!worked(&["chrome", "https://a.example/?headless", "--no-first-run"]));
        for args in [&["chrome", "--remote-debugging-port=0"] as &'static [&'static str], &["chrome", "--headless=new"], &["firefox", "-marionette"], &["chrome", "--enable-automation"]] {
            assert!(worked(args), "{args:?}");
        }
        let script = Process { parent: 1, path: "/usr/bin/python3.12".into(), args: vec!["python3".into(), "/usr/bin/qutebrowser".into()] };
        assert!(is_browser(&script));
    }

    #[test]
    fn what_cannot_be_told_is_not_told() {
        assert_eq!(behind(10, &tree(&[])), None);
        assert_eq!(behind(10, &tree(&[(10, 1, "/usr/bin/flowsta", &[])])), None);
        // Shells all the way, and processes that name each other.
        assert_eq!(behind(10, &tree(&[(10, 9, "/usr/bin/flowsta", &[]), (9, 1, "/bin/sh", &[])])), None);
        assert_eq!(behind(10, &tree(&[(10, 9, "/usr/bin/flowsta", &[]), (9, 8, "/bin/sh", &[]), (8, 9, "/bin/sh", &[])])), None);
    }

    #[test]
    fn a_path_is_read_from_the_persons_own_folder() {
        assert_eq!(shown("/home/ada/.local/bin/claude", Some("/home/ada")), "~/.local/bin/claude");
        assert_eq!(shown("/home/adam/claude", Some("/home/ada")), "/home/adam/claude");
        assert_eq!(shown("C:\\Users\\ada\\x.exe", Some("C:\\Users\\ada")), "~\\x.exe");
        assert_eq!(shown("/opt/x", None), "/opt/x");
        assert_eq!(shown("/opt/\u{202E}x\n\u{3164}y", None), "/opt/xy");
        assert_eq!(shown(&format!("/{}", "x".repeat(500)), None).chars().count(), SHOWN_MAX);
        assert_eq!(shown("/opt/x", Some("/")), "/opt/x");
    }

    #[test]
    fn the_systems_words_are_read() {
        let tcp = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   1: 0100007F:6C81 0100007F:CC75 01 00000000:00000000 00:00000000 00000000  1000        0 12 1 0 20 4 30 10 -1
   2: 0100007F:CC75 0100007F:6C81 01 00000000:00000000 00:00000000 00000000  1000        0 13 1 0 20 4 30 10 -1";
        assert_eq!(inode_of(tcp, 52341, 27777), Some(13));
        assert_eq!(inode_of(tcp, 52342, 27777), None);
        assert_eq!(parent_in_stat("812 (a (odd) name) S 501 812 812 0"), Some(501));
        let lsof = "p500\nn127.0.0.1:27777->127.0.0.1:52341\np812\nn127.0.0.1:52341->127.0.0.1:27777\n";
        assert_eq!(pid_in_lsof(lsof, 52341, 500), Some(812));
        assert_eq!(pid_in_lsof(lsof, 52341, 812), None);
        assert_eq!(parent_and_path("  501 /Applications/Some App.app/Contents/MacOS/app\n"), Some((501, "/Applications/Some App.app/Contents/MacOS/app".into())));
    }

    /// The real thing on this system: a process this test starts connects,
    /// and its own process, parent and file are found.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    #[test]
    fn a_real_connection_leads_to_the_process_that_made_it() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let mut client = crate::peer_owner::tests::client_process(&[format!("http://127.0.0.1:{port}/")]).stdout(std::process::Stdio::null()).spawn().expect("curl");
        let (accepted, remote) = server.accept().unwrap();
        let found = platform::client(remote.port(), port);
        let process = found.and_then(platform::look);
        drop(accepted);
        let _ = client.kill();
        let _ = client.wait();
        assert_eq!(found, Some(client.id()));
        let process = process.expect("the process is there to look at");
        assert!(file_name(&process.path).starts_with("curl"), "{}", process.path);
        assert_eq!(process.parent, std::process::id());
        assert!(!is_browser(&process), "{}", process.path);
    }
}
