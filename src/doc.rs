//! 화면과 무관한 문서 로직: 루트 찾기, md 목록, 링크 해석, 프론트매터, `> 미정:` 블록 분리.

use crate::lang::tr;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// 목록에서 빼는 폴더 이름
pub const SKIP_DIRS: &[&str] = &[".git", ".claude", "node_modules", "__pycache__", "vendor", "target"];
const GROUP_ORDER: &[&str] = &["", "wiki", "manuscript", "raw"];

/// `start`에서 위로 올라가며 `wiki/` 폴더나 `CLAUDE.md`가 있는 폴더를 찾는다. 없으면 `start`.
pub fn find_root(start: &Path) -> PathBuf {
    for d in start.ancestors() {
        if d.join("wiki").is_dir() || d.join("CLAUDE.md").is_file() {
            return d.to_path_buf();
        }
    }
    start.to_path_buf()
}

/// 루트 아래 md 파일의 상대 경로(`/` 구분) 목록. 루트 파일 → wiki → manuscript → raw → 나머지 순.
pub fn list_md(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort_by_key(|p| {
        let top = p.split_once('/').map(|(t, _)| t).unwrap_or("");
        let rank = GROUP_ORDER.iter().position(|g| *g == top).unwrap_or(GROUP_ORDER.len());
        (rank, p.contains('/'), p.to_lowercase())
    });
    out
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) {
                walk(root, &path, out);
            }
        } else if name.to_lowercase().ends_with(".md") {
            if let Ok(rel) = path.strip_prefix(root) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

/// 파일 목록과 수정 시각으로 만든 지문. 바뀌면 목록을 다시 그린다.
pub fn signature(root: &Path, files: &[String]) -> u64 {
    let mut h = DefaultHasher::new();
    for f in files {
        f.hash(&mut h);
        if let Ok(m) = std::fs::metadata(root.join(f)).and_then(|m| m.modified()) {
            m.hash(&mut h);
        }
    }
    h.finish()
}

#[derive(Debug, PartialEq)]
pub enum Link {
    /// `https:` 같은 외부 주소
    External,
    /// 문서 안 `#제목`
    Anchor(String),
    /// 프로젝트 안의 md 문서
    Doc(String),
    /// 그 밖의 상대 경로(이미지·폴더 등)
    Other(String),
}

fn has_scheme(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() => {}
        _ => return false,
    }
    for c in chars {
        if c == ':' {
            return true;
        }
        if !(c.is_ascii_alphanumeric() || "+.-".contains(c)) {
            return false;
        }
    }
    false
}

/// 현재 문서(`current`, 루트 기준 상대 경로) 안의 링크 `href`를 해석한다.
pub fn resolve_link(current: &str, href: &str) -> Link {
    let href = href.trim();
    if has_scheme(href) {
        return Link::External;
    }
    if let Some(a) = href.strip_prefix('#') {
        return Link::Anchor(percent_decode(a));
    }
    let path_part = href.split('#').next().unwrap_or("");
    let decoded = percent_decode(path_part);
    let resolved = if let Some(abs) = decoded.strip_prefix('/') {
        normalize("", abs)
    } else {
        normalize(dir_of(current), &decoded)
    };
    if resolved.to_lowercase().ends_with(".md") {
        Link::Doc(resolved)
    } else {
        Link::Other(resolved)
    }
}

pub fn dir_of(p: &str) -> &str {
    p.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
}

fn normalize(base: &str, rel: &str) -> String {
    let mut parts: Vec<&str> = base.split('/').filter(|s| !s.is_empty()).collect();
    for seg in rel.split(['/', '\\']) {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = |c: u8| (c as char).to_digit(16);
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub type Frontmatter = Vec<(String, Vec<String>)>;

/// 맨 앞 `---` 블록을 키·값 목록으로 읽고 나머지 본문을 돌려준다.
pub fn split_frontmatter(text: &str) -> (Frontmatter, &str) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Some(rest) = text.strip_prefix("---\n").or_else(|| text.strip_prefix("---\r\n")) else {
        return (Vec::new(), text);
    };
    let mut offset = 0;
    let mut end = None;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            end = Some((offset, offset + line.len()));
            break;
        }
        offset += line.len();
    }
    let Some((fm_end, body_start)) = end else { return (Vec::new(), text) };

    let mut data: Frontmatter = Vec::new();
    for line in rest[..fm_end].lines() {
        let trimmed = line.trim_start();
        if line.starts_with([' ', '\t']) {
            if let Some(item) = trimmed.strip_prefix("- ") {
                if let Some(last) = data.last_mut() {
                    last.1.push(strip_brackets(item.trim()));
                }
            }
        } else if let Some((k, v)) = line.split_once(':') {
            let k = k.trim();
            if !k.is_empty() && k.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
                let v = v.trim();
                data.push((k.to_string(), if v.is_empty() { vec![] } else { vec![strip_brackets(v)] }));
            }
        }
    }
    (data, &rest[body_start..])
}

fn strip_brackets(v: &str) -> String {
    v.strip_prefix('[').and_then(|x| x.strip_suffix(']')).unwrap_or(v).to_string()
}

/// `text`의 `line`번째 줄(0부터)이 시작하는 바이트 위치. 줄 수를 넘으면 글의 끝.
pub fn line_start(text: &str, line: usize) -> usize {
    match line {
        0 => 0,
        n => text.match_indices('\n').nth(n - 1).map_or(text.len(), |(i, _)| i + 1),
    }
}

/// (원문 위치, 화면 세로 위치) 기준점 사이를 곧게 이어 `offset`의 세로 위치를 어림한다.
/// 기준점은 원문 위치 순서로 준다. 범위를 벗어나면 가까운 끝의 값.
pub fn interpolate_y(anchors: &[(usize, f32)], offset: usize) -> f32 {
    let i = anchors.partition_point(|&(o, _)| o <= offset);
    match (i.checked_sub(1).and_then(|j| anchors.get(j)), anchors.get(i)) {
        (Some(&(a, ya)), Some(&(b, yb))) if b > a => ya + (yb - ya) * (offset - a) as f32 / (b - a) as f32,
        (Some(&(_, y)), _) | (None, Some(&(_, y))) => y,
        (None, None) => 0.0,
    }
}

/// `interpolate_y`의 반대: 화면 세로 위치 `y`에 그려진 원문 위치를 어림한다.
pub fn interpolate_offset(anchors: &[(usize, f32)], y: f32) -> usize {
    let i = anchors.iter().position(|&(_, ay)| ay > y).unwrap_or(anchors.len());
    match (i.checked_sub(1).and_then(|j| anchors.get(j)), anchors.get(i)) {
        (Some(&(a, ya)), Some(&(b, yb))) if yb > ya => a + (b.saturating_sub(a) as f32 * (y - ya) / (yb - ya)) as usize,
        (Some(&(o, _)), _) | (None, Some(&(o, _))) => o,
        (None, None) => 0,
    }
}

/// 브라우저나 메일 프로그램에 넘겨도 되는 주소인지 (`http`, `https`, `mailto`만).
/// 문서에 적힌 다른 종류의 주소(`file:` 등)가 프로그램을 실행시키지 못하게 여기서 거른다.
pub fn is_web_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    let known = ["http://", "https://", "mailto:"].iter().any(|p| lower.len() > p.len() && lower.starts_with(p));
    known && !lower.chars().any(|c| c.is_control())
}

/// 웹 주소를 Windows의 기본 프로그램(브라우저, 메일)으로 연다. 열었으면 `true`.
#[cfg(windows)]
pub fn open_web_url(url: &str) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    if !is_web_url(url) {
        return false;
    }
    let wide = |s: &str| -> Vec<u16> { std::ffi::OsStr::new(s).encode_wide().chain([0]).collect() };
    let (verb, file) = (wide("open"), wide(url.trim()));
    let code = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
    // 32보다 크면 성공이다
    code as usize > 32
}

#[cfg(not(windows))]
pub fn open_web_url(_url: &str) -> bool {
    false
}

#[derive(Debug, PartialEq)]
pub enum Segment {
    /// 보통 마크다운
    Normal(String),
    /// `> 미정:` 인용 블록의 안쪽 마크다운
    Pending(String),
    /// 한 줄에 혼자 있는 이미지
    Image(ImageRef),
    /// 목록 항목 안에 들여 쓴 표 (들여쓰기를 뗀 마크다운, 들여 쓴 칸 수).
    /// 목록 안에 그대로 두면 표가 글 옆에 붙어 그려져서 따로 떼어 그린다.
    Table(String, usize),
}

/// 이미지에 지정한 크기(px): (가로, 세로). 세로가 없으면 원본 비율을 따른다. 전체가 없으면 원본 크기.
pub type ImageSize = Option<(u32, Option<u32>)>;

/// 한 줄에 혼자 있는 이미지: `![설명](주소)`, 또는 크기를 적은 `<img src="주소" alt="설명" width="가로">`.
/// 예전 표기 `![설명|가로](주소)`, `![설명|가로x세로](주소)`도 읽는다.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageRef {
    /// 크기 표시를 뗀 설명
    pub alt: String,
    pub url: String,
    pub size: ImageSize,
    /// 본문에서 몇 번째 줄인지 (0부터)
    pub line: usize,
}

/// 본문을 `> 미정` 인용 블록, 혼자 있는 이미지, 목록 안의 표와 나머지로 나눈다. 코드 블록 안은 건드리지 않는다.
#[cfg(test)]
pub fn split_segments(body: &str) -> Vec<Segment> {
    split_segments_lines(body).into_iter().map(|(_, s)| s).collect()
}

/// [`split_segments`]와 같되, 조각마다 본문에서 시작하는 줄(0부터)을 함께 돌려준다.
pub fn split_segments_lines(body: &str) -> Vec<(usize, Segment)> {
    let lines: Vec<&str> = body.lines().collect();
    let mut segs = Vec::new();
    let mut normal = String::new();
    let mut normal_at = 0;
    let mut fence: Option<&str> = None;
    let mut in_list = false;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let t = line.trim_start();
        if let Some(f) = fence {
            if t.starts_with(f) {
                fence = None;
            }
        } else if t.starts_with("```") || t.starts_with("~~~") {
            fence = Some(&t[..3]);
        } else if quote_inner(line).is_some_and(|s| s.trim_start().starts_with("미정")) {
            let at = i;
            let mut inner = String::new();
            while i < lines.len() {
                let Some(s) = quote_inner(lines[i]) else { break };
                inner.push_str(s);
                inner.push('\n');
                i += 1;
            }
            push_normal(&mut segs, &mut normal, normal_at);
            segs.push((at, Segment::Pending(inner)));
            normal_at = i;
            continue;
        } else if let Some((alt, size, url)) = parse_image_line(line) {
            push_normal(&mut segs, &mut normal, normal_at);
            segs.push((i, Segment::Image(ImageRef { alt, url, size, line: i })));
            i += 1;
            normal_at = i;
            continue;
        } else if in_list && line.starts_with("  ") && t.starts_with('|') && lines.get(i + 1).is_some_and(|l| is_table_rule(l)) {
            let at = i;
            let indent = line.len() - t.len();
            let mut table = String::new();
            while i < lines.len() && lines[i].trim_start().starts_with('|') {
                table.push_str(lines[i].trim_start());
                table.push('\n');
                i += 1;
            }
            push_normal(&mut segs, &mut normal, normal_at);
            segs.push((at, Segment::Table(table, indent)));
            normal_at = i;
            continue;
        } else if is_list_item(t) {
            in_list = true;
        } else if !t.is_empty() && t.len() == line.len() {
            in_list = false;
        }
        normal.push_str(line);
        normal.push('\n');
        i += 1;
    }
    push_normal(&mut segs, &mut normal, normal_at);
    segs
}

/// 목록 항목을 시작하는 줄인지 (`- `, `* `, `+ `, `1. `, `1) `)
fn is_list_item(t: &str) -> bool {
    if ["- ", "* ", "+ "].iter().any(|m| t.starts_with(m)) {
        return true;
    }
    let rest = t.trim_start_matches(|c: char| c.is_ascii_digit());
    rest.len() < t.len() && (rest.starts_with(". ") || rest.starts_with(") "))
}

/// 표의 머리글 아래 구분 줄인지 (`|---|:--:|`)
fn is_table_rule(line: &str) -> bool {
    let t = line.trim();
    t.starts_with('|') && t.contains('-') && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

/// 인용 줄(`> ...`, 앞 공백 3칸까지)이면 `>`와 뒤 공백 하나를 뗀 내용을 돌려준다.
fn quote_inner(line: &str) -> Option<&str> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let s = line[indent..].strip_prefix('>')?;
    Some(s.strip_prefix(' ').unwrap_or(s))
}

fn push_normal(segs: &mut Vec<(usize, Segment)>, normal: &mut String, at: usize) {
    if !normal.trim().is_empty() {
        segs.push((at, Segment::Normal(std::mem::take(normal))));
    } else {
        normal.clear();
    }
}

/// 본문의 `[..](..)` 링크 대상 목록(코드 블록 안 포함, 대략적으로).
pub fn link_targets(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = body;
    while let Some(pos) = rest.find("](") {
        rest = &rest[pos + 2..];
        if let Some(end) = rest.find(')') {
            let target = rest[..end].split_whitespace().next().unwrap_or("");
            if !target.is_empty() {
                out.push(target.trim_matches(['<', '>']).to_string());
            }
            rest = &rest[end..];
        }
    }
    out
}

/// 사이드바용 폴더 트리
#[derive(Debug, Default)]
pub struct Dir {
    pub name: String,
    pub path: String,
    pub dirs: Vec<Dir>,
    pub files: Vec<String>,
}

#[cfg(test)]
pub fn build_tree(files: &[String]) -> Dir {
    build_tree_with(files, &[])
}

/// md 파일과 빈 폴더(`empty_dirs`)로 트리를 만든다.
pub fn build_tree_with(files: &[String], empty_dirs: &[String]) -> Dir {
    fn descend<'a>(mut node: &'a mut Dir, dirs: &[&str]) -> &'a mut Dir {
        for (depth, d) in dirs.iter().enumerate() {
            let idx = match node.dirs.iter().position(|x| x.name == *d) {
                Some(i) => i,
                None => {
                    node.dirs.push(Dir {
                        name: d.to_string(),
                        path: dirs[..=depth].join("/"),
                        ..Default::default()
                    });
                    node.dirs.len() - 1
                }
            };
            node = &mut node.dirs[idx];
        }
        node
    }
    let mut root = Dir::default();
    for f in files {
        let parts: Vec<&str> = f.split('/').collect();
        descend(&mut root, &parts[..parts.len() - 1]).files.push(f.clone());
    }
    for d in empty_dirs {
        let parts: Vec<&str> = d.split('/').filter(|s| !s.is_empty()).collect();
        descend(&mut root, &parts);
    }
    root
}

/// 목록에 보이는 한 줄
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub path: String,
    pub is_dir: bool,
    pub depth: usize,
}

/// 폴더 안(하위 폴더 포함)에 찾는 말이 든 문서가 있는지
pub fn dir_matches(d: &Dir, filter: &str) -> bool {
    d.files.iter().any(|f| f.to_lowercase().contains(filter)) || d.dirs.iter().any(|x| dir_matches(x, filter))
}

/// 목록에 보이는 줄을 위에서부터 늘어놓는다. 폴더 안에서는 문서가 먼저, 하위 폴더가 뒤다.
/// 접힌 폴더 안은 뺀다. 찾는 말(`filter`, 소문자)이 있으면 맞는 문서와 그 상위 폴더만 모두 펼쳐서 보여 준다.
pub fn visible_rows(tree: &Dir, open: &HashSet<String>, filter: &str) -> Vec<Row> {
    fn walk(dir: &Dir, depth: usize, open: &HashSet<String>, filter: &str, out: &mut Vec<Row>) {
        for f in &dir.files {
            if filter.is_empty() || f.to_lowercase().contains(filter) {
                out.push(Row { path: f.clone(), is_dir: false, depth });
            }
        }
        for d in &dir.dirs {
            if !filter.is_empty() && !dir_matches(d, filter) {
                continue;
            }
            out.push(Row { path: d.path.clone(), is_dir: true, depth });
            if !filter.is_empty() || open.contains(&d.path) {
                walk(d, depth + 1, open, filter, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(tree, 0, open, filter, &mut out);
    out
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TreeKey {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
}

/// 방향키를 누른 결과
#[derive(Debug, Clone, PartialEq)]
pub enum TreeMove {
    /// 그 줄로 선택을 옮긴다
    Select(usize),
    Open(String),
    Close(String),
    Stay,
}

/// Windows 탐색기의 폴더 트리와 같은 방향키 규칙.
/// 위·아래는 보이는 줄 사이를 옮기고, 오른쪽은 접힌 폴더를 펼치거나 펼쳐진 폴더의 첫 항목으로,
/// 왼쪽은 펼쳐진 폴더를 접거나 상위 폴더로 간다. `all_open`(찾는 중)이면 폴더를 접지 않는다.
pub fn tree_move(rows: &[Row], sel: Option<usize>, open: &HashSet<String>, all_open: bool, key: TreeKey) -> TreeMove {
    if rows.is_empty() {
        return TreeMove::Stay;
    }
    let last = rows.len() - 1;
    let Some(i) = sel.filter(|i| *i <= last) else {
        return TreeMove::Select(if key == TreeKey::End { last } else { 0 });
    };
    let row = &rows[i];
    let opened = row.is_dir && (all_open || open.contains(&row.path));
    match key {
        TreeKey::Up if i > 0 => TreeMove::Select(i - 1),
        TreeKey::Down if i < last => TreeMove::Select(i + 1),
        TreeKey::Home => TreeMove::Select(0),
        TreeKey::End => TreeMove::Select(last),
        TreeKey::Right if row.is_dir && !opened => TreeMove::Open(row.path.clone()),
        TreeKey::Right if opened && rows.get(i + 1).is_some_and(|n| n.depth > row.depth) => TreeMove::Select(i + 1),
        TreeKey::Left if opened && !all_open => TreeMove::Close(row.path.clone()),
        TreeKey::Left => rows[..i].iter().rposition(|r| r.depth < row.depth).map_or(TreeMove::Stay, TreeMove::Select),
        _ => TreeMove::Stay,
    }
}

/// 루트 아래의 완전히 빈 폴더 목록(`/` 구분, 정렬). 목록에서 빼는 폴더와 점으로 시작하는 폴더 안은 보지 않는다.
pub fn list_empty_dirs(root: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        let mut any = false;
        for e in entries.flatten() {
            any = true;
            let name = e.file_name().to_string_lossy().into_owned();
            if e.file_type().is_ok_and(|t| t.is_dir()) && !SKIP_DIRS.contains(&name.as_str()) && !name.starts_with('.') {
                walk(root, &e.path(), out);
            }
        }
        if !any && dir != root {
            if let Ok(rel) = dir.strip_prefix(root) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort_by_key(|p| p.to_lowercase());
    out
}

/// 폴더 안의 파일 개수 (하위 폴더 포함, 종류 가리지 않음)
pub fn count_files(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries.flatten().map(|e| if e.file_type().is_ok_and(|t| t.is_dir()) { count_files(&e.path()) } else { 1 }).sum()
}

/// 새 폴더 이름 검사 (한 단계 이름)
pub fn validate_folder_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(tr("폴더 이름을 입력하세요.", "Enter a folder name.").into());
    }
    if name.contains(BAD_CHARS) {
        return Err(tr("폴더 이름에 \\ / : * ? \" < > | 는 쓸 수 없습니다.", "A folder name cannot contain \\ / : * ? \" < > |").into());
    }
    if name.starts_with('.') || name.ends_with('.') {
        return Err(tr("폴더 이름은 점(.)으로 시작하거나 끝날 수 없습니다.", "A folder name cannot start or end with a dot (.).").into());
    }
    Ok(name.to_string())
}

/// `target`(문서 경로 또는 폴더 경로, 루트 기준)을 링크하고 있는 문서 목록. `target` 안의 문서는 뺀다.
pub fn linked_from(root: &Path, files: &[String], target: &str) -> Vec<String> {
    let prefix = format!("{target}/");
    let hit = |p: &str| p == target || p.starts_with(&prefix);
    files
        .iter()
        .filter(|f| !hit(f))
        .filter(|f| {
            let Ok(text) = std::fs::read_to_string(root.join(f)) else { return false };
            link_targets(&text).iter().any(|t| match resolve_link(f, t) {
                Link::Doc(p) | Link::Other(p) => hit(&p),
                _ => false,
            })
        })
        .cloned()
        .collect()
}

/// 경로가 `old`이거나 그 아래면 `new` 기준으로 바꾼 경로
pub fn moved_path(path: &str, old: &str, new: &str) -> Option<String> {
    if path == old {
        return Some(new.to_string());
    }
    path.strip_prefix(old).and_then(|rest| rest.strip_prefix('/')).map(|rest| format!("{new}/{rest}"))
}

/// 파일이나 폴더를 휴지통으로 보낸다.
#[cfg(windows)]
pub fn trash(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING, SHFILEOPSTRUCTW, SHFileOperationW,
    };
    if !path.exists() {
        return Err(tr("이미 없는 파일입니다.", "The file no longer exists.").into());
    }
    // 셸 함수는 `\\?\` 접두어와 `/` 구분자를 받지 않는다. 경로 끝에는 0이 두 개 있어야 한다.
    let plain = plain_path(path).replace('/', "\\");
    let mut from: Vec<u16> = std::ffi::OsStr::new(&plain).encode_wide().collect();
    from.extend([0, 0]);
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    // 휴지통에 넣을 수 없어 완전히 지워야 하는 경우(네트워크 드라이브 등)에는 Windows가 직접 묻는다.
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI | FOF_WANTNUKEWARNING) as u16;
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 {
        return Err(trf!("휴지통으로 보내지 못했습니다 (오류 {code}).", "Could not move to the Recycle Bin (error {code})."));
    }
    if op.fAnyOperationsAborted != 0 || path.exists() {
        return Err(tr("삭제가 취소되었습니다.", "The delete was cancelled.").into());
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn trash(_path: &Path) -> Result<(), String> {
    Err(tr("이 운영체제에서는 휴지통 삭제를 지원하지 않습니다.", "Recycle Bin delete is not supported on this OS.").into())
}

// ---------------------------------------------------------------------------
// 편집 기능용

/// `from_doc` 문서에서 `to_doc` 문서로 가는 상대 경로 (둘 다 루트 기준)
pub fn relative_path(from_doc: &str, to_doc: &str) -> String {
    let from: Vec<&str> = dir_of(from_doc).split('/').filter(|s| !s.is_empty()).collect();
    let to: Vec<&str> = to_doc.split('/').collect();
    let to_dirs = &to[..to.len() - 1];
    let common = from.iter().zip(to_dirs).take_while(|(a, b)| a == b).count();
    let mut parts = vec![".."; from.len() - common];
    parts.extend(&to[common..]);
    parts.join("/")
}

/// `[보이는 글](상대경로)` 형태의 마크다운 링크
pub fn make_link(text: &str, from_doc: &str, to_doc: &str) -> String {
    let rel = relative_path(from_doc, to_doc);
    let rel = if rel.contains([' ', '(', ')', '<', '>']) { format!("<{rel}>") } else { rel };
    let text = text.replace('[', "\\[").replace(']', "\\]");
    format!("[{text}]({rel})")
}

/// 프론트매터 뒤 첫 `# 제목`
pub fn first_heading(text: &str) -> Option<String> {
    let (_, body) = split_frontmatter(text);
    body.lines()
        .find_map(|l| l.strip_prefix("# "))
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
}

/// 파일 이름 끝의 `.md`를 뗀 이름
pub fn file_stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    if name.to_lowercase().ends_with(".md") { &name[..name.len() - 3] } else { name }
}

const BAD_CHARS: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

/// 새 파일 이름 검사. `.md`가 없으면 붙인다.
pub fn validate_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.eq_ignore_ascii_case(".md") {
        return Err(tr("파일 이름을 입력하세요.", "Enter a file name.").into());
    }
    if name.contains(BAD_CHARS) {
        return Err(tr("파일 이름에 \\ / : * ? \" < > | 는 쓸 수 없습니다.", "A file name cannot contain \\ / : * ? \" < > |").into());
    }
    if name.starts_with('.') {
        return Err(tr("파일 이름은 점(.)으로 시작할 수 없습니다.", "A file name cannot start with a dot (.).").into());
    }
    Ok(if name.to_lowercase().ends_with(".md") { name.to_string() } else { format!("{name}.md") })
}

/// 폴더 경로(루트 기준) 검사. 빈 문자열은 루트. `..`로 밖에 나가는 경로는 막는다.
pub fn validate_folder(folder: &str) -> Result<String, String> {
    let mut parts = Vec::new();
    for seg in folder.trim().split(['/', '\\']) {
        let seg = seg.trim();
        match seg {
            "" | "." => {}
            ".." => return Err(tr("폴더에 .. 는 쓸 수 없습니다.", "A folder path cannot contain ..").into()),
            s if s.contains(BAD_CHARS) || s.starts_with('.') => {
                return Err(trf!("쓸 수 없는 폴더 이름입니다: {s}", "Invalid folder name: {s}"));
            }
            s => parts.push(s),
        }
    }
    Ok(parts.join("/"))
}

/// 줄바꿈을 `\n`으로 맞추고, 원래 CRLF였는지 돌려준다.
pub fn normalize_newlines(text: &str) -> (String, bool) {
    let crlf = text.contains("\r\n");
    (text.replace("\r\n", "\n"), crlf)
}

/// 디스크에 쓸 형태로 되돌린다.
pub fn to_disk(text: &str, crlf: bool) -> String {
    if crlf { text.replace('\n', "\r\n") } else { text.to_string() }
}

/// 임시 파일에 먼저 쓴 뒤 바꿔치기한다. 도중에 실패해도 원본은 그대로 남는다.
pub fn atomic_write(path: &Path, content: &str) -> std::io::Result<()> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.mdedit~"));
    std::fs::write(&tmp, content)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// 같은 이름이 있으면 `이름 (2).md`, `이름 (3).md` … 로 비어 있는 경로를 찾는다.
pub fn unique_path(dir: &Path, file_name: &str) -> PathBuf {
    let first = dir.join(file_name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = stem_ext(file_name);
    (2..).map(|n| dir.join(format!("{stem} ({n}){ext}"))).find(|p| !p.exists()).unwrap()
}

/// 템플릿의 날짜 자리(`YYYY-MM-DD`)를 채운다.
pub fn apply_template(template: &str, date: &str) -> String {
    template.replace("YYYY-MM-DD", date)
}

/// 오늘 날짜 (현지 시간) `YYYY-MM-DD`
pub fn today() -> String {
    #[cfg(windows)]
    {
        let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
        unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
        format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
    }
    #[cfg(not(windows))]
    {
        "YYYY-MM-DD".to_string()
    }
}

/// 글자 위치(char 단위)를 바이트 위치로
pub fn char_to_byte(text: &str, char_idx: usize) -> usize {
    text.char_indices().nth(char_idx).map(|(b, _)| b).unwrap_or(text.len())
}

/// `[start, end)` 글자 구간을 `insert`로 바꾸고, 바뀐 뒤 커서가 갈 글자 위치를 돌려준다.
pub fn replace_chars(text: &mut String, start: usize, end: usize, insert: &str) -> usize {
    let (s, e) = (char_to_byte(text, start.min(end)), char_to_byte(text, start.max(end)));
    text.replace_range(s..e, insert);
    start.min(end) + insert.chars().count()
}

/// 커서 바로 앞이 `[[`이면 그 시작 글자 위치
pub fn wiki_trigger(text: &str, cursor: usize) -> Option<usize> {
    if cursor < 2 {
        return None;
    }
    let b = char_to_byte(text, cursor - 2);
    text[b..].starts_with("[[").then_some(cursor - 2)
}

/// 글자 구간의 문자열
pub fn char_slice(text: &str, start: usize, end: usize) -> &str {
    let (s, e) = (char_to_byte(text, start.min(end)), char_to_byte(text, start.max(end)));
    &text[s..e]
}

/// 커서(또는 선택 구간)에 미리보기에서도 줄이 바뀌는 강제 줄바꿈(`\` + 줄바꿈)을 넣고,
/// 바뀐 뒤 커서 위치를 돌려준다. 빈 줄이거나 이미 `\`로 끝난 줄에서는 줄만 바꾼다.
pub fn insert_hard_break(text: &mut String, start: usize, end: usize) -> usize {
    let (a, b) = (start.min(end), start.max(end));
    let line = text[..char_to_byte(text, a)].rsplit('\n').next().unwrap_or("");
    let plain = line.trim().is_empty() || line.trim_end().ends_with('\\');
    replace_chars(text, a, b, if plain { "\n" } else { "\\\n" })
}

/// 편집 영역 비율을 양쪽 최소 폭이 지켜지게 제한한다. 전체가 너무 좁으면 20~80%로 제한한다.
pub fn clamp_split(ratio: f32, total: f32, min: f32) -> f32 {
    let (lo, hi) = if total >= 2.0 * min { (min / total, 1.0 - min / total) } else { (0.2, 0.8) };
    if ratio.is_finite() { ratio.clamp(lo, hi) } else { 0.5 }
}

// ----------------------------------------------------------------------
// 이미지

/// 뷰어가 그릴 수 있는 이미지 확장자
pub const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"];

pub fn is_image(path: &Path) -> bool {
    path.extension().is_some_and(|e| IMAGE_EXTS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// 파일 이름을 (이름, `.확장자`)로 나눈다.
fn stem_ext(file_name: &str) -> (&str, &str) {
    match file_name.rfind('.') {
        Some(i) if i > 0 => file_name.split_at(i),
        _ => (file_name, ""),
    }
}

/// 줄 전체가 이미지 하나(`![설명](주소)`, 앞 공백 3칸까지)면 (설명의 바이트 구간, 주소, 제목)을 돌려준다.
fn image_parts(line: &str) -> Option<(std::ops::Range<usize>, &str, Option<&str>)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let t = line.trim_end();
    let rest = t[indent..].strip_prefix("![")?;
    let alt_start = indent + 2;
    let alt = alt_start..alt_start + rest.find("](")?;
    let dest = t[alt.end + 2..].strip_suffix(')')?.trim();
    let (url, tail) = if let Some(d) = dest.strip_prefix('<') {
        let end = d.find('>')?;
        (&d[..end], d[end + 1..].trim())
    } else {
        let end = dest.find([' ', '\t']).unwrap_or(dest.len());
        let url = &dest[..end];
        // 괄호가 섞였으면 한 줄에 다른 것이 더 있는 경우다. 일반 마크다운에 맡긴다.
        if url.contains(['(', ')', '<', '>']) {
            return None;
        }
        (url, dest[end..].trim())
    };
    // 주소 뒤에는 "제목"만 올 수 있다
    let titled = tail.len() >= 2 && [('"', '"'), ('\'', '\'')].iter().any(|(a, b)| tail.starts_with(*a) && tail.ends_with(*b));
    if url.is_empty() || !(tail.is_empty() || titled) {
        return None;
    }
    Some((alt, url, titled.then(|| &tail[1..tail.len() - 1])))
}

/// 줄 전체가 `<img ...>` 태그 하나(앞 공백 3칸까지)면 그 속성들을 적힌 순서대로 돌려준다.
/// 이름은 소문자로, 값은 `&quot;` 같은 표기를 푼 글자로.
fn img_attrs(line: &str) -> Option<Vec<(String, Option<String>)>> {
    if line.len() - line.trim_start_matches(' ').len() > 3 {
        return None;
    }
    let t = line.trim();
    if !t.get(..4)?.eq_ignore_ascii_case("<img") {
        return None;
    }
    let inner = t[4..].strip_suffix('>')?;
    let inner = inner.strip_suffix('/').unwrap_or(inner);
    if !inner.starts_with([' ', '\t']) {
        return None;
    }
    let mut attrs = Vec::new();
    let mut rest = inner.trim_start();
    while !rest.is_empty() {
        let end = rest.find(|c: char| c == '=' || c.is_whitespace()).unwrap_or(rest.len());
        let name = &rest[..end];
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':')) {
            return None;
        }
        rest = rest[end..].trim_start();
        let mut value = None;
        if let Some(v) = rest.strip_prefix('=') {
            let v = v.trim_start();
            let (text, after) = match v.chars().next() {
                Some(q @ ('"' | '\'')) => {
                    let close = v[1..].find(q)?;
                    (&v[1..1 + close], &v[close + 2..])
                }
                _ => {
                    let e = v.find(char::is_whitespace).unwrap_or(v.len());
                    if e == 0 || v[..e].contains(['<', '>', '"', '\'']) {
                        return None;
                    }
                    (&v[..e], &v[e..])
                }
            };
            value = Some(unescape_attr(text));
            rest = after.trim_start();
        }
        attrs.push((name.to_ascii_lowercase(), value));
    }
    Some(attrs)
}

fn attr<'a>(attrs: &'a [(String, Option<String>)], name: &str) -> Option<&'a str> {
    attrs.iter().find(|(n, _)| n == name).and_then(|(_, v)| v.as_deref())
}

/// `<img>`의 `width`, `height`에 적힌 픽셀 크기. 퍼센트처럼 픽셀이 아닌 값은 크기가 없는 것으로 본다.
fn img_size(attrs: &[(String, Option<String>)]) -> ImageSize {
    let px = |name: &str| {
        let s = attr(attrs, name)?.trim();
        let s = s.strip_suffix("px").unwrap_or(s).trim();
        (!s.is_empty() && s.len() <= 5 && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse::<u32>().ok()).flatten().filter(|n| *n > 0)
    };
    px("width").map(|w| (w, px("height")))
}

/// 속성들로 `<img>` 줄을 만든다. 크기는 다른 속성 뒤에 적는다.
fn img_line(indent: &str, attrs: &[(String, Option<String>)], size: ImageSize) -> String {
    let mut s = format!("{indent}<img");
    for (name, value) in attrs.iter().filter(|(n, _)| n != "width" && n != "height") {
        s.push(' ');
        s.push_str(name);
        if let Some(v) = value {
            s.push_str(&format!("=\"{}\"", escape_attr(v)));
        }
    }
    if let Some((w, h)) = size {
        s.push_str(&format!(" width=\"{w}\""));
        if let Some(h) = h {
            s.push_str(&format!(" height=\"{h}\""));
        }
    }
    s.push('>');
    s
}

fn escape_attr(v: &str) -> String {
    v.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

fn unescape_attr(v: &str) -> String {
    v.replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// 마크다운에서 문장 부호 앞에 붙인 `\`를 뗀다 (`\[` → `[`).
fn unescape_markdown(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek().is_some_and(|n| n.is_ascii_punctuation()) {
            continue;
        }
        out.push(c);
    }
    out
}

/// 설명 끝의 `|가로` 또는 `|가로x세로`를 뗀다.
fn split_alt_size(alt: &str) -> (&str, ImageSize) {
    let px = |s: &str| {
        let s = s.trim();
        (!s.is_empty() && s.len() <= 5 && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse::<u32>().ok()).flatten().filter(|n| *n > 0)
    };
    if let Some((base, spec)) = alt.rsplit_once('|') {
        let size = match spec.split_once(['x', 'X']) {
            Some((w, h)) => px(w).zip(px(h)).map(|(w, h)| (w, Some(h))),
            None => px(spec).map(|w| (w, None)),
        };
        if size.is_some() {
            return (base, size);
        }
    }
    (alt, None)
}

/// 줄 전체가 이미지 하나면 (설명, 크기, 주소)
pub fn parse_image_line(line: &str) -> Option<(String, ImageSize, String)> {
    if let Some((alt, url, _)) = image_parts(line) {
        let (alt, size) = split_alt_size(&line[alt]);
        return Some((alt.to_string(), size, url.to_string()));
    }
    let attrs = img_attrs(line)?;
    let url = attr(&attrs, "src")?.trim();
    if url.is_empty() {
        return None;
    }
    Some((attr(&attrs, "alt").unwrap_or("").to_string(), img_size(&attrs), url.to_string()))
}

/// 이미지 줄의 크기를 바꾼다(`None`이면 크기 표시를 지운다). 이미지 줄이 아니면 `None`.
///
/// 마크다운에는 이미지 크기를 적는 문법이 없어서, 크기는 다른 도구들도 읽는 `<img ... width="300">`으로 적는다.
/// 크기를 지우면 `![설명](주소)`로 돌아간다.
pub fn set_image_size(line: &str, size: ImageSize) -> Option<String> {
    let indent = &line[..line.len() - line.trim_start_matches(' ').len()];
    if let Some((alt, url, title)) = image_parts(line) {
        let (base, _) = split_alt_size(&line[alt.clone()]);
        if size.is_none() {
            return Some(format!("{}{}{}", &line[..alt.start], base, &line[alt.end..]));
        }
        let mut attrs = vec![("src".to_string(), Some(url.to_string())), ("alt".to_string(), Some(unescape_markdown(base)))];
        if let Some(t) = title {
            attrs.push(("title".to_string(), Some(t.to_string())));
        }
        return Some(img_line(indent, &attrs, size));
    }
    let attrs = img_attrs(line)?;
    let url = attr(&attrs, "src")?.trim();
    if url.is_empty() {
        return None;
    }
    // 크기를 지울 때, 마크다운으로 적을 수 있는 속성만 있으면 `![설명](주소)`로 되돌린다
    let plain = attrs.iter().all(|(n, _)| matches!(n.as_str(), "src" | "alt" | "title" | "width" | "height"));
    if size.is_some() || !plain {
        return Some(img_line(indent, &attrs, size));
    }
    let mut md = image_markdown(attr(&attrs, "alt").unwrap_or(""), url);
    if let Some(t) = attr(&attrs, "title").filter(|t| !t.is_empty() && !t.contains('"')) {
        md.insert_str(md.len() - 1, &format!(" \"{t}\""));
    }
    Some(format!("{indent}{md}"))
}

/// 글의 `line`번째 줄(0부터)을 `f`가 돌려준 줄로 바꾼다. 바꿨으면 `true`.
pub fn rewrite_line(text: &mut String, line: usize, f: impl FnOnce(&str) -> Option<String>) -> bool {
    let mut start = 0;
    for (i, l) in text.split('\n').enumerate() {
        if i == line {
            let Some(new) = f(l) else { return false };
            let end = start + l.len();
            text.replace_range(start..end, &new);
            return true;
        }
        start += l.len() + 1;
    }
    false
}

/// 이미지 주소가 가리키는 곳
#[derive(Debug, PartialEq)]
pub enum ImageSrc {
    /// `http(s)://` 주소
    Web(String),
    /// 컴퓨터 안의 파일
    File(PathBuf),
    /// `data:` 등 그대로 넘길 주소
    Other(String),
}

fn is_absolute_path(s: &str) -> bool {
    let b = s.as_bytes();
    (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'/' || b[2] == b'\\'))
        || s.starts_with("\\\\")
        || s.starts_with("//")
}

/// 현재 문서 안의 이미지 주소를 해석한다. 상대 경로는 문서가 있는 폴더 기준, `/`로 시작하면 프로젝트 기준.
pub fn resolve_image(root: &Path, current: &str, url: &str) -> ImageSrc {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return ImageSrc::Web(url.to_string());
    }
    if lower.starts_with("file://") {
        let rest = percent_decode(&url[7..]);
        let rest = if is_absolute_path(rest.trim_start_matches('/')) { rest.trim_start_matches('/').to_string() } else { rest };
        return ImageSrc::File(PathBuf::from(rest));
    }
    if is_absolute_path(url) {
        return ImageSrc::File(PathBuf::from(percent_decode(url)));
    }
    if has_scheme(url) {
        return ImageSrc::Other(url.to_string());
    }
    let decoded = percent_decode(url.split(['#', '?']).next().unwrap_or(""));
    let rel = match decoded.strip_prefix('/') {
        Some(abs) => normalize("", abs),
        None => normalize(dir_of(current), &decoded),
    };
    ImageSrc::File(root.join(rel))
}

/// 경로를 `/`로 구분한 보통 글자로. Windows의 `\\?\` 접두어는 뗀다.
pub fn plain_path(path: &Path) -> String {
    let s = path.to_string_lossy();
    let s = match s.strip_prefix(r"\\?\UNC\") {
        Some(unc) => format!(r"\\{unc}"),
        None => s.strip_prefix(r"\\?\").unwrap_or(&s).to_string(),
    };
    s.replace('\\', "/")
}

/// egui 파일 로더가 읽는 `file://` 주소
pub fn file_uri(path: &Path) -> String {
    let s = plain_path(path);
    if s.starts_with("//") { format!("file:{s}") } else { format!("file:///{s}") }
}

/// `path`가 `root` 안에 있으면 루트 기준 상대 경로(`/` 구분)
pub fn path_in_root(root: &Path, path: &Path) -> Option<String> {
    let root = std::fs::canonicalize(root).ok()?;
    let path = std::fs::canonicalize(path).ok()?;
    let rel = path.strip_prefix(&root).ok()?;
    Some(rel.to_string_lossy().replace('\\', "/"))
}

fn same_content(a: &Path, b: &Path) -> bool {
    let len = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
    len(a).is_some() && len(a) == len(b) && std::fs::read(a).ok() == std::fs::read(b).ok()
}

/// `src`를 `dir`로 복사한다. 같은 내용의 파일이 이미 있으면 복사하지 않고 그 파일을 쓴다.
/// 이름만 같고 내용이 다르면 `이름 (2).png`처럼 번호를 붙인다. (놓인 경로, 새로 복사했는지)
pub fn copy_into(src: &Path, dir: &Path) -> std::io::Result<(PathBuf, bool)> {
    let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "image".into());
    let (stem, ext) = stem_ext(&name);
    let mut n = 1;
    loop {
        let cand = if n == 1 { dir.join(&name) } else { dir.join(format!("{stem} ({n}){ext}")) };
        if !cand.exists() {
            std::fs::create_dir_all(dir)?;
            std::fs::copy(src, &cand)?;
            return Ok((cand, true));
        }
        if same_content(src, &cand) {
            return Ok((cand, false));
        }
        n += 1;
    }
}

/// `![설명](주소)` 형태의 이미지 줄
pub fn image_markdown(alt: &str, dest: &str) -> String {
    let dest = if dest.contains([' ', '(', ')']) { format!("<{dest}>") } else { dest.to_string() };
    let alt = alt.replace('[', "\\[").replace(']', "\\]").replace('|', " ");
    format!("![{alt}]({dest})")
}

/// 글자 구간을 `block`으로 바꾸되, 앞뒤가 줄 중간이면 줄을 나눠 `block`이 혼자 줄을 차지하게 한다.
/// 바뀐 뒤 커서 위치(넣은 내용 바로 뒤)를 돌려준다.
pub fn insert_block(text: &mut String, start: usize, end: usize, block: &str) -> usize {
    let (a, b) = (start.min(end), start.max(end));
    let (ab, bb) = (char_to_byte(text, a), char_to_byte(text, b));
    let pre = if text[..ab].is_empty() || text[..ab].ends_with('\n') { "" } else { "\n" };
    let post = if text[bb..].starts_with('\n') { "" } else { "\n" };
    let cursor = replace_chars(text, a, b, &format!("{pre}{block}{post}"));
    cursor - post.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_files_and_backlinks() {
        let root = std::env::temp_dir().join(format!("mdedit-tree-{}", std::process::id()));
        let w = |rel: &str, text: &str| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        w("wiki/index.md", "[한라산](places/hallasan.md) [애월](places/aewol.md)");
        w("wiki/places/hallasan.md", "[애월](aewol.md) ![사진](pics/a.png)");
        w("wiki/places/aewol.md", "[한라산](hallasan.md)");
        w("wiki/places/pics/a.png", "x");
        w("wiki/plans/outline.md", "[장소들](../places/hallasan.md)");
        w(".git/empty/keep.txt", "x");
        std::fs::create_dir_all(root.join("wiki/새 폴더")).unwrap();
        std::fs::create_dir_all(root.join("빈것/안쪽")).unwrap();
        std::fs::create_dir_all(root.join(".git/비어있음")).unwrap();
        std::fs::create_dir_all(root.join("target/비어있음")).unwrap();

        // 빈 폴더만, 숨김·제외 폴더는 빼고
        assert_eq!(list_empty_dirs(&root), vec!["wiki/새 폴더", "빈것/안쪽"]);
        let files = list_md(&root);
        let tree = build_tree_with(&files, &list_empty_dirs(&root));
        let wiki = tree.dirs.iter().find(|d| d.name == "wiki").unwrap();
        assert!(wiki.dirs.iter().any(|d| d.path == "wiki/새 폴더" && d.files.is_empty()));
        assert_eq!(tree.dirs.iter().find(|d| d.name == "빈것").unwrap().dirs[0].path, "빈것/안쪽");

        assert_eq!(count_files(&root.join("wiki/places")), 3);
        assert_eq!(count_files(&root.join("wiki/새 폴더")), 0);

        // 문서를 링크한 문서, 폴더 안을 링크한 문서
        assert_eq!(linked_from(&root, &files, "wiki/places/hallasan.md"), vec!["wiki/index.md", "wiki/places/aewol.md", "wiki/plans/outline.md"]);
        assert_eq!(linked_from(&root, &files, "wiki/places"), vec!["wiki/index.md", "wiki/plans/outline.md"]);
        assert_eq!(linked_from(&root, &files, "wiki/places/pics"), vec!["wiki/places/hallasan.md"]);
        assert!(linked_from(&root, &files, "wiki/plans/outline.md").is_empty());
        std::fs::remove_dir_all(&root).unwrap();

        assert_eq!(validate_folder_name(" 새 폴더 ").unwrap(), "새 폴더");
        assert!(validate_folder_name("").is_err());
        assert!(validate_folder_name("a/b").is_err());
        assert!(validate_folder_name("..").is_err());
        assert!(validate_folder_name(".숨김").is_err());

        assert_eq!(moved_path("a/b/c.md", "a/b", "a/x").as_deref(), Some("a/x/c.md"));
        assert_eq!(moved_path("a/b", "a/b", "a/x").as_deref(), Some("a/x"));
        assert_eq!(moved_path("a/bc/d.md", "a/b", "a/x"), None);
    }

    #[test]
    fn line_positions_are_interpolated() {
        let text = "가\n\n나다\n";
        assert_eq!(line_start(text, 0), 0);
        assert_eq!(line_start(text, 1), 4);
        assert_eq!(line_start(text, 2), 5);
        assert_eq!(line_start(text, 3), text.len());
        assert_eq!(line_start(text, 9), text.len());
        // 블록 둘: 0..10이 0~20px, 30..40이 50~70px. 사이(목록·표 등)는 곧게 잇는다.
        let anchors = [(0, 0.0), (10, 20.0), (30, 50.0), (40, 70.0)];
        assert_eq!(interpolate_y(&anchors, 0), 0.0);
        assert_eq!(interpolate_y(&anchors, 5), 10.0);
        assert_eq!(interpolate_y(&anchors, 20), 35.0);
        assert_eq!(interpolate_y(&anchors, 30), 50.0);
        assert_eq!(interpolate_y(&anchors, 99), 70.0);
        assert_eq!(interpolate_y(&[], 3), 0.0);
        // 반대 방향: 화면 위치에서 원문 위치
        assert_eq!(interpolate_offset(&anchors, -5.0), 0);
        assert_eq!(interpolate_offset(&anchors, 10.0), 5);
        assert_eq!(interpolate_offset(&anchors, 35.0), 20);
        assert_eq!(interpolate_offset(&anchors, 60.0), 35);
        assert_eq!(interpolate_offset(&anchors, 999.0), 40);
        assert_eq!(interpolate_offset(&[], 3.0), 0);
    }

    #[test]
    fn only_web_addresses_go_to_the_browser() {
        assert!(is_web_url("https://commonmark.org"));
        assert!(is_web_url("  HTTP://example.com/a?b=c#d "));
        assert!(is_web_url("mailto:someone@example.com"));
        assert!(!is_web_url("https://"));
        assert!(!is_web_url("file:///C:/Windows/System32/calc.exe"));
        assert!(!is_web_url("C:/Windows/System32/calc.exe"));
        assert!(!is_web_url("javascript:alert(1)"));
        assert!(!is_web_url("ms-settings:display"));
        assert!(!is_web_url("https://example.com/\u{0}x"));
        assert!(!is_web_url("notes/other.md"));
        // 같은 위치의 기준점이 겹치면 뒤의 값
        assert_eq!(interpolate_y(&[(0, 4.0), (0, 9.0), (8, 17.0)], 0), 9.0);
    }

    #[test]
    fn image_lines_are_parsed_and_resized() {
        assert_eq!(parse_image_line("![한라산 일출](images/hallasan.png)"), Some(("한라산 일출".into(), None, "images/hallasan.png".into())));
        assert_eq!(parse_image_line("  ![한라산 일출|300](<images/한라산 일출.png>)  "), Some(("한라산 일출".into(), Some((300, None)), "images/한라산 일출.png".into())));
        assert_eq!(parse_image_line("![|120](a.png \"제목\")"), Some(("".into(), Some((120, None)), "a.png".into())));
        assert_eq!(parse_image_line("![A|B](a.png)"), Some(("A|B".into(), None, "a.png".into())));
        // 줄에 다른 것이 섞였으면 이미지 줄이 아니다
        assert_eq!(parse_image_line("글 ![a](a.png)"), None);
        assert_eq!(parse_image_line("![a](a.png) 뒤에 글 (참고)"), None);
        assert_eq!(parse_image_line("![a](a.png) ![b](b.png)"), None);
        assert_eq!(parse_image_line("- ![a](a.png)"), None);
        assert_eq!(parse_image_line("    ![a](a.png)"), None);
        assert_eq!(parse_image_line("[![a](a.png)](b.md)"), None);

        // 가로x세로
        assert_eq!(parse_image_line("![한라산|300x150](a.png)"), Some(("한라산".into(), Some((300, Some(150))), "a.png".into())));
        assert_eq!(parse_image_line("![한라산|300X150](a.png)"), Some(("한라산".into(), Some((300, Some(150))), "a.png".into())));
        assert_eq!(parse_image_line("![한라산|300x](a.png)"), Some(("한라산|300x".into(), None, "a.png".into())));
        assert_eq!(parse_image_line("![한라산|0x10](a.png)"), Some(("한라산|0x10".into(), None, "a.png".into())));
        assert_eq!(parse_image_line("![3x4 격자](a.png)"), Some(("3x4 격자".into(), None, "a.png".into())));

        // 크기는 `<img>`로 적는다. 예전 `|크기` 표기는 크기를 바꿀 때 `<img>`로 넘어간다.
        assert_eq!(set_image_size("![한라산](a.png)", Some((300, None))).unwrap(), "<img src=\"a.png\" alt=\"한라산\" width=\"300\">");
        assert_eq!(set_image_size("![한라산|300](<a b.png> \"t\")", Some((150, None))).unwrap(), "<img src=\"a b.png\" alt=\"한라산\" title=\"t\" width=\"150\">");
        assert_eq!(set_image_size("![한라산|300](a.png)", Some((300, Some(80)))).unwrap(), "<img src=\"a.png\" alt=\"한라산\" width=\"300\" height=\"80\">");
        assert_eq!(set_image_size("  ![a\\[1\\] \"b\" & c](a.png)", Some((9, None))).unwrap(), "  <img src=\"a.png\" alt=\"a[1] &quot;b&quot; &amp; c\" width=\"9\">");
        assert_eq!(set_image_size("![한라산|300x80](a.png)", None).unwrap(), "![한라산](a.png)");
        assert_eq!(set_image_size("그냥 글", Some((1, None))), None);

        // `<img>` 줄 읽기: 속성 순서와 따옴표 종류는 가리지 않는다
        assert_eq!(parse_image_line("<img src=\"a.png\" alt=\"한라산\" width=\"300\">"), Some(("한라산".into(), Some((300, None)), "a.png".into())));
        assert_eq!(parse_image_line("  <IMG width='300' height=\"80px\" alt='a &quot;b&quot; &amp; c' src='img/a b.png' />"), Some(("a \"b\" & c".into(), Some((300, Some(80))), "img/a b.png".into())));
        assert_eq!(parse_image_line("<img src=a.png width=120>"), Some(("".into(), Some((120, None)), "a.png".into())));
        assert_eq!(parse_image_line("<img src=\"a.png\" width=\"50%\">"), Some(("".into(), None, "a.png".into())));
        assert_eq!(parse_image_line("<img src=\"a.png\" height=\"80\">"), Some(("".into(), None, "a.png".into())));
        assert_eq!(parse_image_line("<img alt=\"a\">"), None);
        assert_eq!(parse_image_line("<img src=\"a.png\"> 뒤에 글"), None);
        assert_eq!(parse_image_line("<img src=\"a.png\"><img src=\"b.png\">"), None);
        assert_eq!(parse_image_line("글 <img src=\"a.png\">"), None);
        assert_eq!(parse_image_line("<imgx src=\"a.png\">"), None);
        assert_eq!(parse_image_line("    <img src=\"a.png\">"), None);

        // `<img>` 줄의 크기 바꾸기: 다른 속성은 그대로 두고, 크기를 지우면 마크다운으로 돌아간다
        assert_eq!(set_image_size("<img src=\"a.png\" alt=\"한라산\" width=\"300\" height=\"80\">", Some((200, None))).unwrap(), "<img src=\"a.png\" alt=\"한라산\" width=\"200\">");
        assert_eq!(set_image_size("<img width=\"300\" src=\"a.png\" align=\"right\">", Some((200, Some(50)))).unwrap(), "<img src=\"a.png\" align=\"right\" width=\"200\" height=\"50\">");
        assert_eq!(set_image_size("<img src=\"a b.png\" alt=\"a[1]\" title=\"t\" width=\"300\">", None).unwrap(), "![a\\[1\\]](<a b.png> \"t\")");
        assert_eq!(set_image_size("<img src=\"a.png\" align=\"right\" width=\"300\">", None).unwrap(), "<img src=\"a.png\" align=\"right\">");
        // 적은 줄을 다시 읽으면 같은 값이 나온다
        let line = set_image_size("![a\\[1\\] \"b\"](<a b.png>)", Some((120, Some(60)))).unwrap();
        assert_eq!(parse_image_line(&line), Some(("a[1] \"b\"".into(), Some((120, Some(60))), "a b.png".into())));

        let mut s = String::from("# 제목\n![a](a.png)\n끝");
        assert!(rewrite_line(&mut s, 1, |l| set_image_size(l, Some((80, None)))));
        assert_eq!(s, "# 제목\n<img src=\"a.png\" alt=\"a\" width=\"80\">\n끝");
        assert!(!rewrite_line(&mut s, 0, |l| set_image_size(l, Some((80, None)))));
        assert!(!rewrite_line(&mut s, 9, |l| set_image_size(l, Some((80, None)))));

        // 목록 안에 들여 쓴 표는 따로 떼고, 목록 밖의 표와 코드 블록 안은 그대로 둔다
        let segs = split_segments_lines("- 가\n\n  | a | b |\n  |---|---|\n  | 1 | 2 |\n- 나\n\n글\n\n| c |\n|---|\n\n- 다\n  ```\n  | x |\n  |---|\n  ```\n");
        assert_eq!(segs.len(), 3, "{segs:?}");
        assert_eq!(segs[0], (0, Segment::Normal("- 가\n\n".into())));
        assert_eq!(segs[1], (2, Segment::Table("| a | b |\n|---|---|\n| 1 | 2 |\n".into(), 2)));
        assert_eq!(segs[2].0, 5);
        let segs = split_segments("글\n\n![a|50](a.png)\n\n```\n![b](b.png)\n```\n");
        assert_eq!(segs.len(), 3);
        assert_eq!(segs[1], Segment::Image(ImageRef { alt: "a".into(), url: "a.png".into(), size: Some((50, None)), line: 2 }));
        let segs = split_segments("글\n<img src=\"a.png\" alt=\"a\" width=\"50\">\n\n```\n<img src=\"b.png\">\n```\n");
        assert_eq!(segs.len(), 3);
        assert_eq!(segs[1], Segment::Image(ImageRef { alt: "a".into(), url: "a.png".into(), size: Some((50, None)), line: 1 }));
    }

    #[test]
    fn image_sources_resolve() {
        let root = Path::new("D:/proj");
        let cur = "wiki/places/hallasan.md";
        assert_eq!(resolve_image(root, cur, "images/a.png"), ImageSrc::File(root.join("wiki/places/images/a.png")));
        assert_eq!(resolve_image(root, cur, "../img/b%20c.png"), ImageSrc::File(root.join("wiki/img/b c.png")));
        assert_eq!(resolve_image(root, cur, "/raw/d.png"), ImageSrc::File(root.join("raw/d.png")));
        assert_eq!(resolve_image(root, cur, "C:/Users/me/그림.png"), ImageSrc::File(PathBuf::from("C:/Users/me/그림.png")));
        assert_eq!(resolve_image(root, cur, "file:///C:/x/y.png"), ImageSrc::File(PathBuf::from("C:/x/y.png")));
        assert_eq!(resolve_image(root, cur, "HTTPS://example.com/a.png"), ImageSrc::Web("HTTPS://example.com/a.png".into()));
        assert_eq!(resolve_image(root, cur, "data:image/png;base64,AAAA"), ImageSrc::Other("data:image/png;base64,AAAA".into()));

        assert_eq!(file_uri(Path::new(r"\\?\D:\proj\a b.png")), "file:///D:/proj/a b.png");
        assert_eq!(file_uri(Path::new(r"\\server\share\a.png")), "file://server/share/a.png");
        assert_eq!(plain_path(Path::new(r"C:\Users\me\그림.png")), "C:/Users/me/그림.png");
        assert!(is_image(Path::new("a.PNG")) && is_image(Path::new("b.webp")) && !is_image(Path::new("c.md")) && !is_image(Path::new("png")));
        assert!(is_image(Path::new("d.svg")) && is_image(Path::new("e.BMP")) && !is_image(Path::new("svg")));
    }

    #[test]
    fn images_are_copied_without_duplicates() {
        let base = std::env::temp_dir().join(format!("mdedit-img-{}", std::process::id()));
        let (src, other, dir) = (base.join("src"), base.join("other"), base.join("proj/images"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(src.join("그림.png"), b"one").unwrap();
        std::fs::write(other.join("그림.png"), b"two").unwrap();

        assert_eq!(copy_into(&src.join("그림.png"), &dir).unwrap(), (dir.join("그림.png"), true));
        // 같은 파일을 다시 넣으면 복사하지 않는다
        assert_eq!(copy_into(&src.join("그림.png"), &dir).unwrap(), (dir.join("그림.png"), false));
        // 이름만 같고 내용이 다르면 번호를 붙인다
        assert_eq!(copy_into(&other.join("그림.png"), &dir).unwrap(), (dir.join("그림 (2).png"), true));
        assert_eq!(copy_into(&other.join("그림.png"), &dir).unwrap(), (dir.join("그림 (2).png"), false));
        assert_eq!(std::fs::read(dir.join("그림.png")).unwrap(), b"one");
        assert_eq!(std::fs::read(src.join("그림.png")).unwrap(), b"one");
        assert_eq!(path_in_root(&base.join("proj"), &dir.join("그림.png")).as_deref(), Some("images/그림.png"));
        assert_eq!(path_in_root(&base.join("proj"), &src.join("그림.png")), None);
        std::fs::remove_dir_all(&base).unwrap();

        assert_eq!(image_markdown("한라산", "images/hallasan.png"), "![한라산](images/hallasan.png)");
        assert_eq!(image_markdown("a[1]", "C:/내 그림/a (1).png"), "![a\\[1\\]](<C:/내 그림/a (1).png>)");

        let mut s = String::from("첫 줄\n둘째 줄");
        let cur = insert_block(&mut s, 3, 3, "![a](a.png)");
        assert_eq!(s, "첫 줄\n![a](a.png)\n둘째 줄");
        assert_eq!(cur, 15);
        let mut s = String::from("가나");
        let cur = insert_block(&mut s, 1, 1, "![a](a.png)");
        assert_eq!(s, "가\n![a](a.png)\n나");
        assert_eq!(cur, 13);
        let mut s = String::new();
        assert_eq!(insert_block(&mut s, 0, 0, "X"), 1);
        assert_eq!(s, "X\n");
    }

    #[test]
    fn hard_break_and_split() {
        let mut s = String::from("첫 줄둘째 줄");
        let cur = insert_hard_break(&mut s, 3, 3);
        assert_eq!(s, "첫 줄\\\n둘째 줄");
        assert_eq!(cur, 5);
        // 선택 구간은 줄바꿈으로 바뀐다
        let mut s = String::from("가나다라");
        assert_eq!(insert_hard_break(&mut s, 3, 1), 3);
        assert_eq!(s, "가\\\n라");
        // 빈 줄, 이미 `\`로 끝난 줄에서는 줄만 바꾼다
        let mut s = String::from("문단\n\n");
        insert_hard_break(&mut s, 4, 4);
        assert_eq!(s, "문단\n\n\n");
        let mut s = String::from("줄\\");
        insert_hard_break(&mut s, 2, 2);
        assert_eq!(s, "줄\\\n");

        assert_eq!(clamp_split(0.5, 1000.0, 240.0), 0.5);
        assert_eq!(clamp_split(0.05, 1000.0, 240.0), 0.24);
        assert_eq!(clamp_split(0.99, 1000.0, 240.0), 0.76);
        assert_eq!(clamp_split(0.05, 300.0, 240.0), 0.2);
        assert_eq!(clamp_split(f32::NAN, 1000.0, 240.0), 0.5);
    }

    #[test]
    fn relative_paths_and_links() {
        assert_eq!(relative_path("wiki/plans/jeju.md", "wiki/places/jeju/hallasan.md"), "../places/jeju/hallasan.md");
        assert_eq!(relative_path("wiki/places/jeju/hallasan.md", "wiki/places/jeju/aewol.md"), "aewol.md");
        assert_eq!(relative_path("wiki/index.md", "wiki/plans/outline.md"), "plans/outline.md");
        assert_eq!(relative_path("README.md", "wiki/index.md"), "wiki/index.md");
        assert_eq!(relative_path("wiki/plans/a.md", "README.md"), "../../README.md");
        assert_eq!(make_link("한라산", "wiki/plans/jeju.md", "wiki/places/jeju/hallasan.md"), "[한라산](../places/jeju/hallasan.md)");
        assert_eq!(make_link("a [b]", "x.md", "raw/새 메모.md"), "[a \\[b\\]](<raw/새 메모.md>)");
        // 만든 링크를 다시 해석하면 원래 문서로 돌아온다
        let link = make_link("t", "wiki/plans/jeju.md", "wiki/tips/jeju/transport.md");
        let target = link.split_once("](").unwrap().1.trim_end_matches(')');
        assert_eq!(resolve_link("wiki/plans/jeju.md", target), Link::Doc("wiki/tips/jeju/transport.md".into()));
    }

    #[test]
    fn headings_and_stems() {
        assert_eq!(first_heading("---\ntype: x\n---\n\n# 한라산\n## 요약\n").as_deref(), Some("한라산"));
        assert_eq!(first_heading("## 소제목만\n"), None);
        assert_eq!(file_stem("wiki/places/jeju/hallasan.md"), "hallasan");
    }

    #[test]
    fn names_and_folders_are_checked() {
        assert_eq!(validate_name(" 서귀포 ").unwrap(), "서귀포.md");
        assert_eq!(validate_name("seogwipo.MD").unwrap(), "seogwipo.MD");
        assert!(validate_name("").is_err());
        assert!(validate_name("a/b").is_err());
        assert!(validate_name(".hidden").is_err());
        assert_eq!(validate_folder("wiki\\places/").unwrap(), "wiki/places");
        assert_eq!(validate_folder("").unwrap(), "");
        assert!(validate_folder("../밖").is_err());
        assert!(validate_folder("wiki/.claude").is_err());
    }

    #[test]
    fn newlines_round_trip() {
        let (t, crlf) = normalize_newlines("a\r\nb\r\n");
        assert_eq!((t.as_str(), crlf), ("a\nb\n", true));
        assert_eq!(to_disk(&t, crlf), "a\r\nb\r\n");
        let (t, crlf) = normalize_newlines("a\nb\n");
        assert_eq!(to_disk(&t, crlf), "a\nb\n");
    }

    #[test]
    fn editing_helpers() {
        let mut s = String::from("애월은 [[ 간다");
        assert_eq!(wiki_trigger(&s, 6), Some(4));
        assert_eq!(wiki_trigger(&s, 5), None);
        let cur = replace_chars(&mut s, 4, 6, "[애월](aewol.md)");
        assert_eq!(s, "애월은 [애월](aewol.md) 간다");
        assert_eq!(cur, 4 + "[애월](aewol.md)".chars().count());
        assert_eq!(char_slice("가나다라", 1, 3), "나다");
        assert_eq!(char_slice("가나다라", 3, 1), "나다");
        assert_eq!(apply_template("updated: YYYY-MM-DD", "2026-12-15"), "updated: 2026-12-15");
        assert_eq!(today().len(), 10);
    }

    #[test]
    fn writes_are_atomic_and_names_unique() {
        let dir = std::env::temp_dir().join(format!("mdedit-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.md");
        atomic_write(&p, "하나").unwrap();
        atomic_write(&p, "둘").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "둘");
        assert!(!dir.join(".a.md.mdedit~").exists());
        assert_eq!(unique_path(&dir, "a.md"), dir.join("a (2).md"));
        assert_eq!(unique_path(&dir, "b.md"), dir.join("b.md"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn links_resolve_relative_to_current_doc() {
        let cur = "wiki/plans/jeju.md";
        assert_eq!(resolve_link(cur, "../places/jeju/hallasan.md"), Link::Doc("wiki/places/jeju/hallasan.md".into()));
        assert_eq!(resolve_link("wiki/places/jeju/hallasan.md", "aewol.md"), Link::Doc("wiki/places/jeju/aewol.md".into()));
        assert_eq!(resolve_link(cur, "./threads.md#t-01"), Link::Doc("wiki/plans/threads.md".into()));
        assert_eq!(resolve_link(cur, "/README.md"), Link::Doc("README.md".into()));
        assert_eq!(resolve_link(cur, "%ED%95%9C%EB%9D%BC%EC%82%B0.md"), Link::Doc("wiki/plans/한라산.md".into()));
        assert_eq!(resolve_link(cur, "https://example.com"), Link::External);
        assert_eq!(resolve_link(cur, "#요약"), Link::Anchor("요약".into()));
        assert_eq!(resolve_link(cur, "img/map.png"), Link::Other("wiki/plans/img/map.png".into()));
    }

    #[test]
    fn frontmatter_is_parsed_and_removed() {
        let text = "---\ntype: place\nupdated: 2026-12-15\nsources:\n  - plans/jeju.md\n  - raw/memo.md\ntags: [a, b]\n---\n# 한라산\n";
        let (fm, body) = split_frontmatter(text);
        assert_eq!(fm[0], ("type".into(), vec!["place".into()]));
        assert_eq!(fm[2], ("sources".into(), vec!["plans/jeju.md".into(), "raw/memo.md".into()]));
        assert_eq!(fm[3], ("tags".into(), vec!["a, b".into()]));
        assert_eq!(body, "# 한라산\n");
        let (fm, body) = split_frontmatter("# 제목\n---\n");
        assert!(fm.is_empty());
        assert_eq!(body, "# 제목\n---\n");
    }

    #[test]
    fn pending_quotes_are_split_out() {
        let body = "## 기본 정보\n- 소속: 기사\n\n> 미정: 나이, 외모\n> 미정: 출신\n\n> 그냥 인용\n\n```\n> 미정: 코드 안\n```\n";
        let segs = split_segments(body);
        assert_eq!(segs.len(), 3);
        assert_eq!(segs[0], Segment::Normal("## 기본 정보\n- 소속: 기사\n\n".into()));
        assert_eq!(segs[1], Segment::Pending("미정: 나이, 외모\n미정: 출신\n".into()));
        match &segs[2] {
            Segment::Normal(s) => {
                assert!(s.contains("> 그냥 인용"));
                assert!(s.contains("> 미정: 코드 안"));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn link_targets_are_collected() {
        let t = link_targets("[애월](aewol.md), [우도](udo.md \"제목\") ![지도](<img/a b.png>)");
        assert_eq!(t, vec!["aewol.md", "udo.md", "img/a"]);
    }

    #[test]
    fn tree_groups_by_folder_in_order() {
        let files: Vec<String> = ["README.md", "wiki/index.md", "wiki/places/jeju/hallasan.md", "wiki/plans/outline.md"]
            .iter().map(|s| s.to_string()).collect();
        let t = build_tree(&files);
        assert_eq!(t.files, vec!["README.md"]);
        let wiki = &t.dirs[0];
        assert_eq!((wiki.name.as_str(), wiki.files.len()), ("wiki", 1));
        assert_eq!(wiki.dirs[0].dirs[0].path, "wiki/places/jeju");
        assert_eq!(wiki.dirs[1].name, "plans");
    }

    #[test]
    fn root_and_listing_on_example_project() {
        // 예시 프로젝트 안쪽 폴더에서 시작해도 위로 올라가 wiki/ 가 있는 폴더를 찾는다
        let start = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/ko/wiki/places/jeju");
        let root = find_root(&start);
        assert!(root.ends_with("examples/ko"), "root = {}", root.display());
        let files = list_md(&root);
        assert_eq!(files.first().map(String::as_str), Some("README.md"));
        assert!(files.iter().any(|f| f == "wiki/index.md"));
        assert!(files.iter().any(|f| f == "wiki/places/jeju/hallasan.md"));
    }

    #[test]
    fn tree_rows_and_arrow_keys() {
        let files: Vec<String> = ["CLAUDE.md", "wiki/index.md", "wiki/places/a.md", "wiki/places/sub/b.md", "raw/x.md"].iter().map(|s| s.to_string()).collect();
        let tree = build_tree_with(&files, &["wiki/empty".to_string()]);
        let mut open: HashSet<String> = HashSet::from(["wiki".to_string()]);
        let paths = |open: &HashSet<String>, filter: &str| visible_rows(&tree, open, filter).into_iter().map(|r| format!("{}{}{}", "  ".repeat(r.depth), r.path, if r.is_dir { "/" } else { "" })).collect::<Vec<_>>();
        assert_eq!(paths(&open, ""), ["CLAUDE.md", "wiki/", "  wiki/index.md", "  wiki/places/", "  wiki/empty/", "raw/"]);

        let rows = visible_rows(&tree, &open, "");
        let mv = |sel, key| tree_move(&rows, sel, &open, false, key);
        // 위·아래: 접힌 폴더 안은 건너뛰고, 끝에서는 멈춘다
        assert_eq!(mv(Some(3), TreeKey::Down), TreeMove::Select(4));
        assert_eq!(mv(Some(0), TreeKey::Up), TreeMove::Stay);
        assert_eq!(mv(Some(5), TreeKey::Down), TreeMove::Stay);
        assert_eq!(mv(Some(2), TreeKey::Home), TreeMove::Select(0));
        assert_eq!(mv(Some(2), TreeKey::End), TreeMove::Select(5));
        // 선택이 없으면 처음(End는 끝)부터
        assert_eq!(mv(None, TreeKey::Down), TreeMove::Select(0));
        assert_eq!(mv(None, TreeKey::End), TreeMove::Select(5));
        // 오른쪽: 접힌 폴더는 펼치고, 펼쳐진 폴더는 첫 항목으로, 문서에서는 그대로
        assert_eq!(mv(Some(3), TreeKey::Right), TreeMove::Open("wiki/places".into()));
        assert_eq!(mv(Some(1), TreeKey::Right), TreeMove::Select(2));
        assert_eq!(mv(Some(2), TreeKey::Right), TreeMove::Stay);
        // 왼쪽: 펼쳐진 폴더는 접고, 그 밖에는 상위 폴더로
        assert_eq!(mv(Some(1), TreeKey::Left), TreeMove::Close("wiki".into()));
        assert_eq!(mv(Some(2), TreeKey::Left), TreeMove::Select(1));
        assert_eq!(mv(Some(3), TreeKey::Left), TreeMove::Select(1));
        assert_eq!(mv(Some(0), TreeKey::Left), TreeMove::Stay);
        assert_eq!(mv(Some(5), TreeKey::Left), TreeMove::Stay);

        // 펼쳐진 빈 폴더에서 오른쪽은 그대로
        open.insert("wiki/empty".into());
        let rows2 = visible_rows(&tree, &open, "");
        assert_eq!(tree_move(&rows2, Some(4), &open, false, TreeKey::Right), TreeMove::Stay);

        // 찾는 중에는 맞는 것만 모두 펼쳐 보이고, 폴더를 접지 않는다
        let none = HashSet::new();
        assert_eq!(paths(&none, "b.md"), ["wiki/", "  wiki/places/", "    wiki/places/sub/", "      wiki/places/sub/b.md"]);
        let found = visible_rows(&tree, &none, "b.md");
        assert_eq!(tree_move(&found, Some(1), &none, true, TreeKey::Left), TreeMove::Select(0));
        assert_eq!(tree_move(&found, Some(1), &none, true, TreeKey::Right), TreeMove::Select(2));
    }
}
