# Markdown Editor

[한국어](README.md) | **English**

A small native Markdown viewer and editor for Windows, made for folders of notes that link to each other.
It runs as a single `mdedit.exe` in its own window. It does not use a browser or a WebView.

![Editing a note with the live preview next to the source](docs/screenshots/en-edit.png)

## Features

- **View and edit.** Documents open rendered. `Ctrl+E` switches to the source with a live preview beside it, and the divider between them can be dragged. Switching between view and edit keeps your place: the part you were looking at comes to the top.
- **Preview follows the cursor.** Moving the cursor in the editor brings that part into view in the preview. If it is already visible nothing moves; otherwise it is scrolled to about the middle. While this is on, a `Follow` badge sits at the top right of the preview and lights up when the preview moves. Click the badge or use `Settings` to turn it off.
- **Links between documents.** Click a link to follow it and use `Alt+←` / `Alt+→` to go back and forward. `Ctrl+K`, or typing `[[`, opens a search by file name or title and inserts a relative link. Web links open in the default browser.
- **Find and replace.** `Ctrl+F` finds in the current document, highlights every match, and `Enter` / `Shift+Enter` step through them. `Ctrl+H` opens the replace row (from view mode it switches to edit mode). Set the scope to `Whole folder`, or press `Ctrl+Shift+F`, to search every document in the open folder; matches are listed per document in a results panel at the bottom, and clicking one opens that document at the match. Replace only applies to the open document.
- **Documents that do not exist yet.** Links to missing documents are listed at the top of the page. Clicking such a link offers to create the document in that place.
- **Images.** Local and web images (png, jpg, gif, webp, bmp, svg) are shown in the page. An svg is drawn as a still picture and stays sharp at any size. Drop image files onto the window or use `File → Insert image`. For an image outside the project folder the editor asks whether to copy it in or link to the original path, and it can remember the answer.
- **Image size.** Drag the handles on an image in the edit preview. The size is written into the source as `<img src="path" alt="alt" width="300">` (keep ratio), with `height="150"` added when width and height are set separately. Other Markdown tools such as GitHub show it at the same size.
- **File list that works like Windows Explorer.** Click to select, double-click or click the arrow to expand, arrow keys to move, `F2` to rename in place, `Delete` to move to the Recycle Bin after a confirmation. Right-click for new document, new folder, rename, show in Explorer and delete.
- **Templates.** A new document starts from the `_template.md` in its folder, if there is one, and `YYYY-MM-DD` in the template becomes today's date.
- **Careful saving.** If a file changes on disk while you are editing it, the editor tells you and lets you choose between reloading and overwriting. It asks before discarding unsaved changes.
- **Refresh.** The document and the file list are read again on their own when they change outside. `F5`, or the refresh button next to `→`, reads them right away and also picks up images replaced under the same name and folder-wide search results. Your place and unsaved text are kept.
- **Front matter.** YAML front matter is shown as a small table above the document.
- **Light and dark themes, English and Korean.** The interface follows the Windows display language at first (Korean if Windows is in Korean, English otherwise). Change it under `Settings`.

| Viewing | Inserting a link |
|---|---|
| ![A rendered note with front matter and an image](docs/screenshots/en-view.png) | ![Searching for a document to link to](docs/screenshots/en-picker.png) |

## Getting it

Download `mdedit.exe` from the [Releases](https://github.com/HappNJLand/Markdown-Editor/releases) page and run it. There is no installer.
The file is not code-signed, so Windows may show a SmartScreen warning the first time.

To build it yourself, install a recent stable [Rust](https://www.rust-lang.org/tools/install) toolchain (MSVC) and run:

```
cargo build --release
```

The result is `target/release/mdedit.exe`.

## Opening a folder

```
mdedit.exe [folder | file.md]
```

You can also drop a folder or an `.md` file onto `mdedit.exe` or onto an open window, or use `File → Open file` / `Open folder`.

Started with no argument, it reopens the folder you had open last time. On the first run, after you closed the folder before exiting, or when that folder no longer exists, it shows an empty start screen. Drop a folder or an `.md` file on it, or click the box in the middle, to open one.
`File → Close folder` closes the open folder.

The editor shows one project folder at a time. Starting from the location you give it, it walks up the folder tree and uses the first folder that contains a `wiki/` folder or a `CLAUDE.md` file. If it finds neither, it uses the location you gave it.
Folders named `.git`, `.claude`, `node_modules`, `__pycache__`, `vendor` and `target` are left out of the list.

## Try the example

[`examples/en`](examples/en) is a small made-up set of travel notes that uses every feature above.

```
mdedit.exe examples\en
```

Start at `wiki/index.md`, then open `wiki/reference/formatting.md` and press `Ctrl+E` to see the source next to the result.

## Keyboard

| Key | Action |
|---|---|
| `Ctrl+E` | Switch between view and edit |
| `Ctrl+S` | Save |
| `Ctrl+K` or `[[` | Insert a link to another document |
| `Ctrl+Enter` | Line break that also shows in the preview (ends the line with `\`) |
| `Ctrl+F` | Find (`Enter` / `F3` next, `Shift+Enter` / `Shift+F3` previous, `Esc` to close) |
| `Ctrl+H` | Replace (`Tab` moves between the two fields, `Enter` in the replace field replaces one) |
| `Ctrl+Shift+F` | Find in the whole folder (`↑` `↓` to move in the results, `Enter` to open, `Esc` to close) |
| `Ctrl+N` | New document |
| `Ctrl+O` | Open file |
| `F5` | Refresh (document, file list, images, folder-wide search results) |
| `Alt+←` / `Alt+→` | Back / forward |
| `↑` `↓` `←` `→`, `Home`, `End` | Move in the file list, collapse and expand folders |
| `Enter` | Open the selected document, or expand or collapse the selected folder |
| `F2` | Rename (`Enter` to confirm, `Esc` to cancel) |
| `Delete` | Move to the Recycle Bin (asks first) |

## Settings

Change these under `Settings` in the menu bar.

| Setting | What it does |
|---|---|
| Language | System default, 한국어, English |
| When inserting an image from outside the project folder | Ask every time, copy into the project without asking, or link to the original path without asking |
| Folder to copy images into | A folder name under the document's folder. Leave it empty to copy next to the document |
| Preview follows the cursor while editing | When on, the preview shows the part where the cursor is in the editor. It is on at first, and the `Follow` badge at the top right of the preview toggles it too |

Light and dark are switched with the button at the top right of the window.

## Good to know

- Windows only. It has been used on Windows 11.
- Markdown has no syntax for image size, so a sized image is written as an HTML `<img>` tag. The older `![alt|300](path)` notation is still read, and becomes `<img>` when you resize that image again.
- Only an image that is alone on its line can be resized.
- Only `http`, `https` and `mailto` links are opened outside the editor. Other kinds of addresses are not opened.
- Keeping your place between view and edit also works block by block.
- The preview follows the cursor block by block (headings, paragraphs). Inside a long list or table it goes to an approximate position.
- A quote block that starts with `미정` (Korean for "undecided") is highlighted. This comes from the notes the editor was first written for.
- Settings are kept in `%APPDATA%\mdedit`.
- Comments in the source code are written in Korean.

## Development

```
cargo test
```

`src/doc.rs` holds the logic that does not depend on the window (file list, links, images, names) together with its tests. `src/find.rs` holds the text handling for find and replace together with its tests. `src/main.rs` is the window. `src/lang.rs` holds the language switch; each piece of interface text is written in both languages where it is used. `src/selftest.rs` is a debug-only helper that drives the window through its states against a copy of `examples/ko`.

## License

[MIT](LICENSE)
