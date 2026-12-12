//! SyncTeX inverse search: ⌘/Ctrl+Shift+click a spot in the PDF to open the
//! matching LaTeX source line in your editor (Skim-style).
//!
//! Kvikk runs the `synctex` tool that ships with TeX Live to map the click to a
//! source file and line, then runs a configurable editor command. The default
//! command targets Neovim with VimTeX; see `README.md` for other editors.

use std::{
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::Sender,
    thread,
};

/// Default editor command. `%f` is the source file, `%l` the line and `%c` the
/// column. Placeholders are substituted after the command is split into
/// arguments, so paths with spaces need no extra quoting.
pub const DEFAULT_INVERSE_SEARCH: &str = "nvim --headless -c \"VimtexInverseSearch %l '%f'\"";

const CONFIG_KEY: &str = "inverse_search";
const ENV_OVERRIDE: &str = "KVIKK_INVERSE_SEARCH";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceLocation {
    pub file: PathBuf,
    pub line: u32,
    pub column: u32,
}

/// Runs inverse search on a background thread and reports a one-line status
/// message (success or the reason it failed) through `report`.
///
/// `page` is 1-based; `x` and `y_from_top` are PDF points measured from the
/// page's top-left corner, which is what `synctex edit` expects.
pub fn spawn_inverse_search(
    pdf: PathBuf,
    page: usize,
    x: f32,
    y_from_top: f32,
    report: Sender<String>,
    repaint: egui::Context,
) {
    let spawned = thread::Builder::new()
        .name("synctex-inverse-search".into())
        .spawn(move || {
            let message = match inverse_search(&pdf, page, x, y_from_top) {
                Ok(location) => format!(
                    "Opened {}:{}",
                    location
                        .file
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| location.file.display().to_string()),
                    location.line
                ),
                Err(error) => format!("Inverse search: {error}"),
            };
            let _ = report.send(message);
            repaint.request_repaint();
        });
    if spawned.is_err() {
        eprintln!("kvikk: could not start inverse search thread");
    }
}

fn inverse_search(pdf: &Path, page: usize, x: f32, y_from_top: f32) -> Result<SourceLocation, String> {
    let search_path = search_path();
    let synctex = find_program("synctex", &search_path).ok_or_else(|| {
        "could not find the `synctex` tool. It comes with TeX Live / MacTeX.".to_string()
    })?;

    let output = Command::new(&synctex)
        .arg("edit")
        .arg("-o")
        .arg(format!("{page}:{x:.2}:{y_from_top:.2}:{}", pdf.display()))
        .env("PATH", &search_path)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("could not run synctex: {error}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let location = parse_synctex_edit(&stdout).ok_or_else(|| {
        "no SyncTeX data for this spot. Compile with `-synctex=1` (latexmk: `-synctex=1`).".to_string()
    })?;

    let template = editor_command_template();
    let args = split_command(&template)?;
    let args: Vec<String> = args.iter().map(|arg| substitute(arg, &location)).collect();
    let (program, rest) = args
        .split_first()
        .ok_or_else(|| "the inverse_search command is empty".to_string())?;
    let program_path = find_program(program, &search_path)
        .ok_or_else(|| format!("could not find `{program}` for the inverse_search command"))?;

    let result = Command::new(program_path)
        .args(rest)
        .env("PATH", &search_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|error| format!("could not run `{program}`: {error}"))?;
    if !result.status.success() {
        let stderr = String::from_utf8_lossy(&result.stderr);
        let detail = stderr.lines().find(|line| !line.trim().is_empty()).unwrap_or("").trim();
        return Err(format!("`{program}` failed ({}) {detail}", result.status));
    }

    Ok(location)
}

/// Parses the first match from `synctex edit` output.
pub fn parse_synctex_edit(output: &str) -> Option<SourceLocation> {
    let mut file = None;
    let mut line = None;
    let mut column = 0u32;
    for raw in output.lines() {
        let entry = raw.trim();
        if let Some(value) = entry.strip_prefix("Input:") {
            if file.is_some() {
                break; // Only the first record is used.
            }
            file = Some(value.trim().to_owned());
        } else if let Some(value) = entry.strip_prefix("Line:") {
            if line.is_none() {
                line = value.trim().parse::<i64>().ok();
            }
        } else if let Some(value) = entry.strip_prefix("Column:") {
            column = value.trim().parse::<i64>().ok().filter(|c| *c > 0).unwrap_or(0) as u32;
        }
    }
    let file = file?;
    let line = line.filter(|line| *line > 0)? as u32;
    let path = PathBuf::from(&file);
    // synctex often reports paths like `/dir/./main.tex`.
    let file = fs::canonicalize(&path).unwrap_or(path);
    Some(SourceLocation { file, line, column })
}

/// Editor command, in priority order: `KVIKK_INVERSE_SEARCH`, the
/// `inverse_search = …` line in the config file, then the VimTeX default.
fn editor_command_template() -> String {
    if let Ok(value) = env::var(ENV_OVERRIDE) {
        if !value.trim().is_empty() {
            return value;
        }
    }
    config_path()
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|text| config_value(&text, CONFIG_KEY))
        .unwrap_or_else(|| DEFAULT_INVERSE_SEARCH.to_owned())
}

/// `~/.config/kvikk/kvikk.conf` (or `$XDG_CONFIG_HOME/kvikk/kvikk.conf`).
pub fn config_path() -> Option<PathBuf> {
    let base = env::var_os("XDG_CONFIG_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|home| home.join(".config")))?;
    Some(base.join("kvikk").join("kvikk.conf"))
}

/// Reads `key = value` from a simple config file. Lines starting with `#` are comments.
pub fn config_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let line = line.trim();
        if line.starts_with('#') {
            return None;
        }
        let (name, value) = line.split_once('=')?;
        (name.trim() == key)
            .then(|| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    })
}

/// Splits a command line into arguments with shell-like quoting: '…' is taken
/// literally, "…" allows \" and \\, and a bare backslash escapes the next character.
/// No shell is involved, so source paths can never be interpreted as commands.
pub fn split_command(command: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_arg = false;
    let mut quote: Option<char> = None;
    let mut chars = command.chars().peekable();

    while let Some(ch) = chars.next() {
        match quote {
            Some('\'') => {
                if ch == '\'' {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            Some(_) => match ch {
                '"' => quote = None,
                '\\' if matches!(chars.peek(), Some('"') | Some('\\')) => {
                    current.push(chars.next().unwrap_or('\\'));
                }
                _ => current.push(ch),
            },
            None => match ch {
                '\'' | '"' => {
                    quote = Some(ch);
                    in_arg = true;
                }
                '\\' => {
                    if let Some(next) = chars.next() {
                        current.push(next);
                        in_arg = true;
                    }
                }
                c if c.is_whitespace() => {
                    if in_arg {
                        args.push(std::mem::take(&mut current));
                        in_arg = false;
                    }
                }
                _ => {
                    current.push(ch);
                    in_arg = true;
                }
            },
        }
    }

    if quote.is_some() {
        return Err("the inverse_search command has an unterminated quote".into());
    }
    if in_arg {
        args.push(current);
    }
    Ok(args)
}

/// Replaces %f (file), %l (line), %c (column) and %% (a literal %).
pub fn substitute(arg: &str, location: &SourceLocation) -> String {
    let mut out = String::with_capacity(arg.len());
    let mut chars = arg.chars();
    while let Some(ch) = chars.next() {
        if ch != '%' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('f') => out.push_str(&location.file.to_string_lossy()),
            Some('l') => out.push_str(&location.line.to_string()),
            Some('c') => out.push_str(&location.column.to_string()),
            Some('%') => out.push('%'),
            Some(other) => {
                out.push('%');
                out.push(other);
            }
            None => out.push('%'),
        }
    }
    out
}

fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

/// Apps opened from Finder get a minimal PATH, so add the usual TeX, Homebrew
/// and Nix locations to whatever PATH Kvikk was started with.
fn search_path() -> OsString {
    let mut dirs: Vec<PathBuf> = env::var_os("PATH")
        .map(|path| env::split_paths(&path).collect())
        .unwrap_or_default();
    if let Some(home) = home_dir() {
        dirs.push(home.join(".nix-profile/bin"));
        dirs.push(home.join(".local/bin"));
        dirs.push(home.join("bin"));
    }
    if let Ok(user) = env::var("USER") {
        dirs.push(PathBuf::from(format!("/etc/profiles/per-user/{user}/bin")));
    }
    for dir in [
        "/Library/TeX/texbin",
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/run/current-system/sw/bin",
        "/nix/var/nix/profiles/default/bin",
        "/usr/bin",
        "/bin",
    ] {
        dirs.push(PathBuf::from(dir));
    }
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|dir| seen.insert(dir.clone()));
    env::join_paths(dirs).unwrap_or_default()
}

fn find_program(name: &str, search_path: &OsString) -> Option<PathBuf> {
    let candidate = Path::new(name);
    if candidate.components().count() > 1 {
        return candidate.is_file().then(|| candidate.to_path_buf());
    }
    env::split_paths(search_path).find_map(|dir| {
        [name.to_owned(), format!("{name}.exe")]
            .into_iter()
            .map(|file| dir.join(file))
            .find(|path| path.is_file())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_the_default_vimtex_command() {
        let args = split_command(DEFAULT_INVERSE_SEARCH).unwrap();
        assert_eq!(args, vec!["nvim", "--headless", "-c", "VimtexInverseSearch %l '%f'"]);
    }

    #[test]
    fn splits_quotes_and_escapes() {
        let args = split_command(r#"code -g 'a b' "c \"d\"" e\ f"#).unwrap();
        assert_eq!(args, vec!["code", "-g", "a b", "c \"d\"", "e f"]);
        assert!(split_command("nvim 'oops").is_err());
    }

    #[test]
    fn substitutes_placeholders_without_rescanning_paths() {
        let location = SourceLocation {
            file: PathBuf::from("/tmp/100%l/main.tex"),
            line: 42,
            column: 3,
        };
        assert_eq!(substitute("%f:%l:%c %% %x", &location), "/tmp/100%l/main.tex:42:3 % %x");
    }

    #[test]
    fn parses_synctex_edit_output() {
        let output = "This is SyncTeX command line utility, version 1.5\n\
            SyncTeX result begin\n\
            Output:/no/such/dir/main.pdf\n\
            Input:/no/such/dir/./chapter 1.tex\n\
            Line:17\n\
            Column:-1\n\
            Offset:0\n\
            Context:\n\
            Input:/no/such/dir/other.tex\n\
            Line:99\n\
            SyncTeX result end\n";
        let location = parse_synctex_edit(output).unwrap();
        assert_eq!(location.file, PathBuf::from("/no/such/dir/./chapter 1.tex"));
        assert_eq!(location.line, 17);
        assert_eq!(location.column, 0);
        assert!(parse_synctex_edit("SyncTeX result begin\nSyncTeX result end\n").is_none());
    }

    #[test]
    fn reads_config_values() {
        let text = "# comment\ninverse_search = code -g %f:%l\nother = 1\n";
        assert_eq!(config_value(text, "inverse_search").as_deref(), Some("code -g %f:%l"));
        assert_eq!(config_value("inverse_search =\n", "inverse_search"), None);
    }
}
