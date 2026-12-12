//! Single-instance messaging over a Unix socket.
//!
//! The running Kvikk listens on a per-user socket. `kvikk --synctex-forward …`
//! (what an editor such as VimTeX calls) connects to it, sends one line and
//! exits, so the request lands in the window that is already open instead of
//! starting a second viewer.
//!
//! Wire format: one UTF-8 line of tab-separated fields:
//! `forward\t<pdf>\t<tex>\t<line>\t<column>`

use crate::{platform, synctex};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForwardRequest {
    pub pdf: PathBuf,
    pub tex: PathBuf,
    pub line: u32,
    pub column: u32,
}

impl ForwardRequest {
    fn encode(&self) -> Option<String> {
        let fields = [
            "forward".to_owned(),
            self.pdf.to_str()?.to_owned(),
            self.tex.to_str()?.to_owned(),
            self.line.to_string(),
            self.column.to_string(),
        ];
        if fields
            .iter()
            .any(|field| field.contains(['\t', '\n', '\r']))
        {
            return None;
        }
        Some(fields.join("\t") + "\n")
    }

    fn decode(line: &str) -> Option<Self> {
        let mut fields = line.trim_end_matches(['\n', '\r']).split('\t');
        if fields.next()? != "forward" {
            return None;
        }
        let pdf = PathBuf::from(fields.next()?);
        let tex = PathBuf::from(fields.next()?);
        let line = fields.next()?.parse().ok()?;
        let column = fields.next()?.parse().ok()?;
        Some(Self {
            pdf,
            tex,
            line,
            column,
        })
    }
}

/// What the UI thread receives once SyncTeX has been consulted.
#[derive(Clone, Debug)]
pub struct ForwardResult {
    pub pdf: PathBuf,
    pub hit: Option<synctex::ForwardHit>,
    pub error: Option<String>,
}

/// Resolve a forward request off the UI thread and queue the result.
fn resolve(request: ForwardRequest) {
    let (hit, error) =
        match synctex::forward(&request.pdf, &request.tex, request.line, request.column) {
            Ok(Some(hit)) => (Some(hit), None),
            Ok(None) => (
                None,
                Some(format!(
                    "SyncTeX found no match for line {} of {}",
                    request.line,
                    request
                        .tex
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("the source")
                )),
            ),
            Err(err) => (None, Some(format!("Forward search: {err}"))),
        };
    platform::enqueue_forward(ForwardResult {
        pdf: request.pdf,
        hit,
        error,
    });
}

#[cfg(unix)]
mod imp {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        os::unix::net::{UnixListener, UnixStream},
        time::{Duration, Instant},
    };

    pub fn socket_path() -> PathBuf {
        let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
        std::env::temp_dir().join(format!("kvikk-{user}.sock"))
    }

    /// Start listening. Returns false if another Kvikk already owns the socket.
    pub fn start_server() -> bool {
        let path = socket_path();
        let listener = match UnixListener::bind(&path) {
            Ok(listener) => listener,
            Err(_) => {
                if UnixStream::connect(&path).is_ok() {
                    return false;
                }
                // A stale socket left behind by a Kvikk that did not exit cleanly.
                let _ = std::fs::remove_file(&path);
                match UnixListener::bind(&path) {
                    Ok(listener) => listener,
                    Err(_) => return false,
                }
            }
        };
        std::thread::Builder::new()
            .name("kvikk-ipc".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut reader = BufReader::new(stream);
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_ok() {
                        if let Some(request) = ForwardRequest::decode(&line) {
                            platform::enqueue_open(request.pdf.clone());
                            resolve(request);
                        }
                    }
                }
            })
            .is_ok()
    }

    fn try_send(message: &str) -> bool {
        match UnixStream::connect(socket_path()) {
            Ok(mut stream) => stream.write_all(message.as_bytes()).is_ok(),
            Err(_) => false,
        }
    }

    /// Send to the running Kvikk. If none is running, start one and retry for
    /// a few seconds while it comes up.
    pub fn send_or_launch(request: &ForwardRequest) -> anyhow::Result<()> {
        let message = request
            .encode()
            .ok_or_else(|| anyhow::anyhow!("paths with tabs or newlines are not supported"))?;
        if try_send(&message) {
            return Ok(());
        }
        launch(&request.pdf)?;
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
            if try_send(&message) {
                return Ok(());
            }
        }
        anyhow::bail!(
            "Kvikk started but did not answer on {}",
            socket_path().display()
        )
    }

    /// Start the GUI without waiting for it. Inside a macOS .app bundle this
    /// goes through `open` so Launch Services treats it as the real app.
    fn launch(pdf: &Path) -> anyhow::Result<()> {
        let exe = std::env::current_exe()?;
        #[cfg(target_os = "macos")]
        if let Some(bundle) = exe
            .ancestors()
            .find(|p| p.extension().is_some_and(|e| e == "app"))
        {
            std::process::Command::new("/usr/bin/open")
                .arg("-a")
                .arg(bundle)
                .arg(pdf)
                .spawn()?;
            return Ok(());
        }
        std::process::Command::new(exe)
            .arg(pdf)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        Ok(())
    }
}

#[cfg(not(unix))]
mod imp {
    use super::*;

    pub fn start_server() -> bool {
        false
    }

    pub fn send_or_launch(_request: &ForwardRequest) -> anyhow::Result<()> {
        anyhow::bail!("forward search from the command line is only supported on macOS and Linux")
    }
}

pub use imp::{send_or_launch, start_server};

/// Parse `--synctex-forward LINE:COLUMN:TEX PDF`.
/// Returns Ok(None) when the arguments are not a forward-search call.
pub fn parse_forward_args(args: &[String]) -> anyhow::Result<Option<ForwardRequest>> {
    let Some(index) = args
        .iter()
        .position(|a| a == "--synctex-forward" || a == "--forward-search")
    else {
        return Ok(None);
    };
    let spec = args
        .get(index + 1)
        .ok_or_else(|| anyhow::anyhow!("--synctex-forward needs LINE:COLUMN:FILE.tex"))?;
    let mut parts = spec.splitn(3, ':');
    let line: u32 = parts
        .next()
        .unwrap_or("")
        .parse()
        .map_err(|_| anyhow::anyhow!("bad line in {spec}"))?;
    let second = parts
        .next()
        .ok_or_else(|| anyhow::anyhow!("bad spec {spec}"))?;
    // Accept both LINE:COLUMN:FILE and LINE:FILE.
    let (column, tex) = match (second.parse::<u32>(), parts.next()) {
        (Ok(column), Some(tex)) => (column, tex.to_owned()),
        (_, rest) => (
            0,
            rest.map_or_else(|| second.to_owned(), |rest| format!("{second}:{rest}")),
        ),
    };

    let pdf = args
        .iter()
        .enumerate()
        .find(|(i, arg)| *i != index && *i != index + 1 && !arg.starts_with("--"))
        .map(|(_, arg)| arg.clone());
    let pdf = pdf.ok_or_else(|| anyhow::anyhow!("--synctex-forward needs the PDF path"))?;
    Ok(Some(ForwardRequest {
        pdf: absolute(Path::new(&pdf)),
        tex: absolute(Path::new(&tex)),
        line: line.max(1),
        column,
    }))
}

fn absolute(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| {
        std::env::current_dir()
            .map(|dir| dir.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_vimtex_style_arguments() {
        let request = parse_forward_args(&args(&[
            "--synctex-forward",
            "12:3:/doc/main.tex",
            "/doc/main.pdf",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(request.line, 12);
        assert_eq!(request.column, 3);
        assert_eq!(request.tex, PathBuf::from("/doc/main.tex"));
        assert_eq!(request.pdf, PathBuf::from("/doc/main.pdf"));
    }

    #[test]
    fn accepts_line_file_and_pdf_first() {
        let request = parse_forward_args(&args(&[
            "/doc/main.pdf",
            "--forward-search",
            "7:/doc/a:b.tex",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(request.line, 7);
        assert_eq!(request.column, 0);
        assert_eq!(request.tex, PathBuf::from("/doc/a:b.tex"));
        assert_eq!(request.pdf, PathBuf::from("/doc/main.pdf"));
    }

    #[test]
    fn plain_open_is_not_a_forward_call() {
        assert!(parse_forward_args(&args(&["/doc/main.pdf"]))
            .unwrap()
            .is_none());
    }

    #[test]
    fn wire_format_round_trips() {
        let request = ForwardRequest {
            pdf: "/a/main.pdf".into(),
            tex: "/a/main.tex".into(),
            line: 5,
            column: 2,
        };
        let encoded = request.encode().unwrap();
        assert_eq!(ForwardRequest::decode(&encoded), Some(request));
    }
}
