<p align="center">
  <img src="assets/logo.png" width="180" alt="kvikk pdf logo">
</p>

# Kvikk PDF

Meaning rapid in Norwegian, Kvikk is designed for rapid PDF navigation and flexible view customization. The goal is to make both deep reading and quickly skimming PDFs as fast and frictionless as possible.

Written in Rust in dialogue with an LLM.

It's completely free and open source! :)

If you’d like to say thanks, the best thing you can do is to contribute to this repo. Feel free to leave a message!

[halvorhansen.no](https://halvorhansen.no)

Licensed under the MIT License.

## Highlights

- Native Rust desktop application. No browser or webview.
- Fast virtualized PDF rendering with a bounded bitmap cache.
- Search embedded PDF text and OCR scanned/image-only pages.
- Select and copy native PDF text with `Ctrl/⌘ C` or the right-click menu.
- Auto-reload: when the PDF changes on disk (for example after a LaTeX build), Kvikk reloads it and keeps your view mode, zoom, and reading position. On by default; toggle it in the toolbar.
- Click PDF links directly. Internal links jump to their destination; web and mail links open in the system app.
- Link hover uses a hand cursor and shows the destination before you click.
- Black fullscreen reading mode and PDF inversion.
- Time-based auto-scroll pacer with fine-grained speeds and a 15 px/s default.
- Page-turn pacer mode that advances a page or page group on a timer, with an on-page countdown bar.
- Visual page-margin cropping that leaves the PDF file untouched.
- Pinch zoom and manual zoom up to 2000%.
- Single-page and multi-page layouts, plus a dynamic whole-document overview.
- Multiple PDF tabs with preserved reading position, keyboard switching, new-tab, and close-tab shortcuts.
- PDFs stay local on your machine.

## Demo usage

![App Demo](kvikk_Demo.gif)

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| `Ctrl/⌘ F` or `/` | Search inside the PDF |
| `Enter` / `Shift+Enter` | Next / previous search result |
| `Esc` | Close search |
| `g45` | Go to page 45 |
| `gg` / `G` | Go to the start / end of the PDF |
| `Home` / `End` or `⌘↑` / `⌘↓` | Go to the start / end of the PDF |
| Hold `?` | Show keyboard commands |
| `S` | Show / hide toolbar |
| `I` | Invert PDF |
| `K` | Play / pause pacer |
| `P` | Switch pacer mode: continuous scroll / timed page turns |
| `J` | Slower pacer (longer time per page in page-turn mode) |
| `L` | Faster pacer (shorter time per page in page-turn mode) |
| `Ctrl/⌘ K` | Crop page margins (visual only; the PDF is not modified) |
| `Space` or `→` | Next page / page group |
| `←` | Previous page / page group (snaps to the top of the current one first) |
| `↓` / `↑` | Scroll down / up; in grid modes, next / previous page group |
| `Shift+Space` | Snap to the top of the current page/group; if already there, go to the previous page/group |
| `+` / `-` | Zoom in / out |
| `O` or `Ctrl/⌘ O` | Open a PDF |
| `Ctrl/⌘ T` | New empty tab |
| `Ctrl/⌘ W` | Close current tab |
| `Ctrl/⌘ + Shift + T` | Reopen the previously closed tab |
| `0` | Reset zoom to 100% |
| Pinch / Ctrl-scroll | Zoom around pointer |
| `1` | Fit width |
| `2` | Fit height |
| `3` | Two-page book spread with no gap at the spine: page 1 alone on the right, then 2–3, 4–5, … |
| `4` | 2 rows of pages; columns adapt to the window |
| `5` | 3 rows of pages; columns adapt to the window |
| `6` | 4 rows of pages; columns adapt to the window |
| `7` | 5 rows of pages; columns adapt to the window |
| `8` | 7 rows of pages; columns adapt to the window |
| `9` | Dynamic overview: fit all or nearly all pages on screen |
| `Ctrl/⌘ 1`–`8` | Switch to tabs 1–8 |
| `Ctrl/⌘ 9` | Switch to the last tab |
| `F` or `⌃⌘F` (macOS) | Toggle fullscreen |
| `Ctrl/⌘ C` or right-click → Copy | Copy selected text |
| `⌘⇧`-click (`Ctrl+Shift`-click) | Jump to the LaTeX source line in your editor (SyncTeX) |

Modes `4`–`8` keep a fixed row count but calculate their column count from the current window shape and the PDF’s average page aspect ratio. Resizing the window therefore changes how many pages fit in each navigation group without changing the requested number of rows. Mode `9` remains a fully dynamic whole-document overview. For example, a ten-page portrait PDF will typically use a compact layout such as 5×2, while a roughly 300-page PDF may use around 24–26 columns depending on the window aspect ratio.

On macOS, `⌘Tab`/`⌘⇧Tab` are normally reserved by the operating system for application switching, so Kvikk supports the conventional `Ctrl/⌘ + Shift + T` shortcut for reopening the most recently closed tab instead.

## LaTeX: jump from the PDF to the source (SyncTeX)

`⌘⇧`-click (`Ctrl+Shift`-click on Linux/Windows) anywhere in a PDF to open the matching line of the `.tex` source in your editor, like Skim's inverse search. Combined with auto-reload this gives a tight edit → build → read loop.

Requirements:

- Compile with SyncTeX enabled, e.g. `latexmk -pdf -synctex=1 main.tex` (VimTeX does this by default).
- The `synctex` tool, which ships with TeX Live and MacTeX. Kvikk also looks in the usual TeX, Homebrew and Nix locations, so it works when launched from Finder.

By default Kvikk runs the VimTeX command, which finds the right running Neovim by itself:

```sh
nvim --headless -c "VimtexInverseSearch %l '%f'"
```

To use something else, put an `inverse_search` line in `~/.config/kvikk/kvikk.conf` (`%f` = file, `%l` = line, `%c` = column; no extra quoting needed around `%f`):

```ini
# Plain Neovim listening on a socket (start it with: nvim --listen /tmp/nvim.sock)
inverse_search = nvim --server /tmp/nvim.sock --remote-send "<C-\\><C-N>:drop %f | %l<CR>"

# VS Code
# inverse_search = code -g %f:%l
```

The `KVIKK_INVERSE_SEARCH` environment variable overrides the config file. The result or any error is shown in the toolbar.

### Forward search: from the source to the PDF

```sh
kvikk --synctex-forward LINE:COLUMN:/path/to/file.tex /path/to/file.pdf
```

If Kvikk is already running, the request goes to the open window over a per-user socket and the command exits right away; otherwise Kvikk is started first. Kvikk opens the PDF (or switches to its tab), scrolls to the line and briefly highlights it. `LINE:FILE` without a column also works. The `.synctex.gz` file is looked for next to the PDF and then in `.aux/`, `aux/`, `build/`, `out/` and `_build/` beside it.

With VimTeX:

```lua
vim.g.vimtex_view_method = "general"
vim.g.vimtex_view_general_viewer = "/Applications/kvikk pdf.app/Contents/MacOS/kvikk"
vim.g.vimtex_view_general_options = "--synctex-forward @line:@col:@tex @pdf"
```

VimTeX checks that the viewer is executable by splitting the setting on spaces, so if the path contains a space, put a small `kvikk` wrapper script on your `PATH` that runs the binary above and set the viewer to `"kvikk"`. `\lv` then jumps to the cursor. To follow the cursor after every build, as Skim's sync option does, add:

```lua
vim.api.nvim_create_autocmd("User", {
  pattern = "VimtexEventCompileSuccess",
  command = "VimtexView",
})
```

## About

This software was initially built as a tool for personal use. But why not share it with others?
It is built around PDFium, egui/eframe, wgpu, and Tesseract OCR. The reader keeps the interface deliberately small while providing unusually fast keyboard navigation, pacing, flexible page layouts, search, selectable text, OCR fallback, inversion, and high-resolution rendering.

## Install kvikk pdf (no Nix required)

### macOS

For normal users, download the `.dmg` from the GitHub Release, open it, and drag **kvikk pdf** onto the **Applications** shortcut. That is the recommended installation method; Nix and Rust are not required.

The release DMG contains the application, PDFium, OCR libraries, and English/Norwegian OCR data. Its **Applications** item is an explicit link to the system `/Applications` directory, not `~/Applications` or a Home Manager folder.

To build from source on macOS without Nix, install Rust and Homebrew, then run:

```sh
./scripts/setup-macos-homebrew.sh
```

The script installs the native Homebrew build dependencies and produces a `.dmg` and `.zip` under `target/`.

### Windows

Windows users can download the `windows-x64.zip` release, extract it, and run `kvikk.exe`. Everything needed at runtime is shipped in that release directory. Nix is not involved.

For a Windows source build, install Rust and vcpkg, then install `tesseract:x64-windows` and `leptonica:x64-windows`; `scripts/package-windows-release.ps1` performs the final packaging.

## Development with Nix

On macOS or Linux:

```sh
nix-shell
cargo run --release
```

Open a PDF directly:

```sh
cargo run --release -- /path/to/document.pdf
```

### Install as a normal macOS app

From the Nix shell:

```sh
./scripts/install-macos-app.sh
```

This builds and installs:

```text
/Applications/kvikk pdf.app
```

After that, launch it from Finder, Spotlight, Raycast, Alfred, or the Dock. You do not need to enter `nix-shell` every time.

## Architecture

- **egui / eframe / wgpu**: native UI and GPU composition.
- **PDFium**: PDF parsing, rendering, text geometry, destinations, and links.
- **Tesseract + Leptonica**: OCR fallback for scanned/image-only pages.
- **Crossbeam channels**: separate PDF and OCR workers so expensive work stays off the UI thread.

PDF pages are virtualized. Only visible and nearby pages are rendered at high resolution; stale render jobs are discarded during rapid zooming/layout changes.

## License

MIT. See [LICENSE](LICENSE).

## Open PDFs from Finder on macOS

The packaged macOS app registers itself as a PDF viewer. After copying **kvikk pdf.app** to Applications, you can:

1. Right-click any PDF in Finder.
2. Choose **Open With → kvikk pdf**.
3. To make Kvikk the default, choose **Get Info → Open with → kvikk pdf → Change All…**.

You can also test the association from Terminal with:

```bash
open -a "kvikk pdf" /path/to/file.pdf
```

Kvikk registers as a PDF viewer and reports successful document opens back to Finder. Opening a PDF from Finder creates a new tab whether Kvikk is launching or already running; if that PDF is already open, Kvikk switches to its tab instead.
