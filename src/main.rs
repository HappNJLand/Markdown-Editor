//! Markdown Editor (mdedit): 폴더 안의 Markdown 문서를 자기 창에 렌더링해 보여 주고 고칠 수 있는 네이티브 편집기.
//!
//! 실행: `mdedit.exe [폴더|파일.md]`. 폴더나 .md 파일을 exe나 열린 창에 끌어다 놓아도 된다.
//! 보여 줄 폴더는 받은 위치에서 위로 올라가며 wiki/나 CLAUDE.md가 있는 폴더. 없으면 받은 위치 그대로.
//!
//! 단축키: Ctrl+E 편집/보기, Ctrl+S 저장, Ctrl+K 또는 `[[` 링크 넣기, Ctrl+N 새 문서, Ctrl+O 열기,
//! Ctrl+Enter 미리보기에서도 줄이 바뀌는 줄바꿈(`\`),
//! Alt+←/→ 뒤로/앞으로.
//!
//! 이미지: 한 줄에 혼자 있는 `![설명](경로)`는 직접 그린다(로컬·웹). 크기는 다른 도구들도 읽는
//! `<img src=".." alt=".." width="300">`(비율 유지, 세로를 따로 정하면 `height`도)으로 적고,
//! 편집 화면 미리보기에서 손잡이를 끌어 바꾼다. 예전 표기 `![설명|300](..)`도 읽는다. 이미지 파일을 끌어다 놓으면 넣는다.
//!
//! 왼쪽 목록 우클릭: 새 문서, 새 폴더, 이름 바꾸기, 탐색기에서 보기, 삭제(확인 후 휴지통).
//! 이름 바꾸기(F2)와 새 폴더는 탐색기처럼 목록에서 제자리 입력한다 (Enter 확정, Esc 취소).
//! 목록 조작도 탐색기를 따른다: 클릭은 선택, 화살표 클릭·더블클릭은 펼침/접힘,
//! 방향키로 이동(↑↓)과 펼침/접힘(←→), Enter로 열기, Delete로 삭제.
//!
//! 인자 없이 실행하면 지난번에 열어 둔 폴더를 다시 연다. 처음이거나, 폴더를 닫고 끝냈거나, 그 폴더가 사라졌으면
//! 빈 화면에서 끌어다 놓거나 눌러서 열게 한다. 열어 둔 폴더는 `파일 → 폴더 닫기`로 닫는다.
//!
//! 화면 문구는 한국어·영어 두 가지다 (`lang.rs`). 처음에는 Windows 표시 언어를 따르고, 설정에서 바꾼다.
//!
//! 빌드: `cargo build --release` (MSVC 툴체인) → target/release/mdedit.exe
//! 테스트: `cargo test`
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
mod lang;
mod doc;
mod find;
#[cfg(debug_assertions)]
mod selftest;

use doc::{Link, Segment};
use lang::tr;
use eframe::egui;
use egui_commonmark_backend::misc::viewer_cache;
use egui_commonmark::{CommonMarkCache, CommonMarkViewer, SearchOptions};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

fn app_title() -> &'static str {
    "Markdown Editor"
}
const MAX_DOC_WIDTH: f32 = 860.0;
/// 링크한 문서가 없을 때 쓰는 문구 (오류가 아니라 아직 없는 문서라는 뜻)
fn missing_label() -> &'static str {
    tr("아직 없는 문서 (삭제됐거나 아직 작성되지 않음)", "Not created yet (deleted or not written)")
}
const EDITOR_ID: &str = "mdedit-editor";
const FIND_ID: &str = "mdedit-find";
const REPLACE_ID: &str = "mdedit-replace";
/// 폴더 전체 찾기에서 보여 줄 결과 수의 한도
const MAX_HITS: usize = 2000;
/// 편집·미리보기 영역 각각의 최소 폭
const MIN_PANE: f32 = 240.0;
/// 두 영역 사이 경계선(끌 수 있는 부분)의 폭
const SPLIT_HANDLE: f32 = 8.0;
/// 커서 줄을 따라갈 때 미리보기에서 보여야 하는 높이 (글 한 줄 남짓)
const FOLLOW_LINE: f32 = 28.0;
/// 미리보기를 옮긴 뒤 '따라가기' 표시가 밝아져 있는 시간(초)
const FOLLOW_FLASH: f32 = 0.9;
/// 화면 맨 위에 보이는 줄을 잴 때 위 가장자리에서 이만큼 안쪽을 본다
const SYNC_PROBE: f32 = 10.0;
/// "새로고침했습니다"를 보여 주는 시간
const REFRESH_NOTE: Duration = Duration::from_secs(2);
/// 끌어서 줄일 수 있는 이미지의 최소 폭
const MIN_IMAGE: f32 = 40.0;
/// svg를 그릴 때 한 변의 최대 픽셀 수
const MAX_SVG_PIXELS: u32 = 4096;
/// 이미지 오른쪽 아래 크기 조절 손잡이의 한 변
const IMAGE_HANDLE: f32 = 14.0;
/// 끌어서 늘릴 수 있는 이미지의 최대 높이
/// 목록에서 한 단계 들여쓰는 폭
const TREE_INDENT: f32 = 16.0;
/// 목록 안의 표를 목록 글에 맞춰 들여 그리는 폭 (들여쓰기 한 단계)
const LIST_INDENT: f32 = 22.0;
const MAX_IMAGE_HEIGHT: f32 = 4000.0;

/// 이미지 크기 조절 손잡이
#[derive(Clone, Copy, PartialEq)]
enum Grip {
    /// 오른쪽 아래 모서리: 지금 비율을 유지한다
    Corner,
    /// 오른쪽 변: 가로만
    Right,
    /// 아래쪽 변: 세로만
    Bottom,
}

fn main() -> eframe::Result {
    // 저장된 설정을 읽기 전까지는 시스템 언어를 쓴다 (창 제목)
    lang::set(lang::system());
    let target = std::env::args_os().nth(1).map(PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(app_title())
            .with_inner_size([1200.0, 800.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native("mdedit", options, Box::new(move |cc| Ok(Box::new(Viewer::new(cc, target)))))
}

/// 저장하지 않은 변경이 있을 때 확인을 거치는 동작
#[derive(Clone)]
enum Action {
    Navigate(String),
    History(isize),
    OpenTarget(PathBuf),
    ExitEdit,
    /// 열어 둔 폴더를 닫고 빈 화면으로
    CloseFolder,
    Close,
}

/// 링크 찾기 창
struct Picker {
    query: String,
    /// 링크로 바꿀 글자 구간 (`[[` 또는 선택 영역)
    range: (usize, usize),
    /// 선택해 둔 글자. 있으면 링크 이름이 된다
    label: String,
    sel: usize,
    focus: bool,
}

/// 새 문서 창
struct NewDocForm {
    intro: Option<String>,
    folder: String,
    name: String,
    use_template: bool,
    error: Option<String>,
    focus: bool,
}

/// 가져오기 창
struct ImportForm {
    sources: Vec<PathBuf>,
    folder: String,
    error: Option<String>,
}

/// 왼쪽 목록에서 고른 동작 (경로는 루트 기준, 최상위는 빈 문자열)
enum TreeCmd {
    Open(String),
    NewDoc(String),
    NewFolder(String),
    Reveal(String),
    /// (경로, 폴더인지)
    Rename(String, bool),
    Delete(String, bool),
}

/// 목록에서 제자리로 이름을 고치는 중인 항목 (탐색기의 이름 바꾸기와 같은 방식)
struct NameForm {
    /// 이름을 바꿀 대상 (루트 기준 경로)
    target: String,
    is_dir: bool,
    name: String,
    error: Option<String>,
    focus: bool,
    /// 방금 '새 폴더'로 만든 폴더인지
    created: bool,
}

/// 목록을 그리는 동안 주고받는 것
struct TreeView<'a> {
    current: &'a str,
    /// 선택한 항목 (경로, 폴더인지)
    selected: Option<(&'a str, bool)>,
    /// 방향키가 목록으로 가는 상태인지 (아니면 선택을 흐리게 그린다)
    focus: bool,
    open: &'a HashSet<String>,
    /// 찾는 중이라 모든 폴더를 펼쳐 보이는지
    all_open: bool,
    /// 열린 문서가 보이도록 스크롤할지
    reveal: bool,
    scroll_to_selected: bool,
    cmd: Option<TreeCmd>,
    select: Option<(String, bool)>,
    /// 접거나 펼칠 폴더
    toggle: Option<String>,
    /// 목록 안을 눌렀는지
    clicked: bool,
    /// 우클릭 메뉴가 떠 있는지
    menu_open: bool,
    rename: Option<NameForm>,
    /// 제자리 이름 입력이 끝났으면 `Some(확정인지)`
    rename_done: Option<bool>,
}

/// 삭제 확인 창
struct DeleteForm {
    path: String,
    is_dir: bool,
    file_count: usize,
    /// 이것을 링크하고 있는 문서
    linked: Vec<String>,
    /// 지우면 저장하지 않은 변경이 사라지는지
    unsaved: bool,
    error: Option<String>,
}

/// 프로젝트 폴더 밖의 이미지를 넣을 때 어떻게 할지 (설정)
#[derive(Clone, Copy, PartialEq, Debug)]
enum OutsideImage {
    /// 매번 묻는다
    Ask,
    /// 묻지 않고 프로젝트로 복사한다
    Copy,
    /// 묻지 않고 원래 경로로 링크한다
    Keep,
}

impl OutsideImage {
    fn key(self) -> &'static str {
        match self {
            OutsideImage::Ask => "ask",
            OutsideImage::Copy => "copy",
            OutsideImage::Keep => "keep",
        }
    }

    fn from_key(key: &str) -> Self {
        match key {
            "copy" => OutsideImage::Copy,
            "keep" => OutsideImage::Keep,
            _ => OutsideImage::Ask,
        }
    }
}

/// 프로젝트 밖 이미지를 어떻게 넣을지 묻는 창
struct ImageForm {
    /// 넣을 이미지 전부 (프로젝트 안의 것도 포함, 넣는 순서)
    paths: Vec<PathBuf>,
    /// 그중 프로젝트 밖에 있는 것 (보여 주기용)
    outside: Vec<String>,
    /// 복사할 폴더 (프로젝트 기준)
    folder: String,
    remember: bool,
    error: Option<String>,
}

/// 폴더 전체 찾기 결과 칸의 한 줄
enum HitRow {
    /// 문서 이름 줄 (경로, 그 문서에서 찾은 개수)
    File(String, usize),
    /// 찾은 곳 (`Find::hits`의 번호)
    Hit(usize),
}

/// 찾기·바꾸기 줄과 폴더 전체 찾기 결과
#[derive(Default)]
struct Find {
    open: bool,
    /// 바꾸기 줄도 보여 줄지 (편집 모드에서만 보인다)
    replace: bool,
    query: String,
    with: String,
    /// 대소문자 구분
    case: bool,
    /// 찾는 범위가 폴더 전체인지
    folder: bool,
    /// 찾기 입력 칸에 한 번 포커스를 줄지
    focus: bool,
    /// 찾기 입력 칸이 포커스를 받으면 검색어를 통째로 선택할지
    select_query: bool,
    /// 입력 칸들을 그린 뒤에 포커스를 옮길 칸 (Tab). 조합 중이던 한글이 먼저 원래 칸에 확정되게 한다.
    focus_next: Option<egui::Id>,
    /// `바꾸기` 버튼의 자리
    replace_rect: Option<egui::Rect>,
    /// 편집 모드: 편집 내용에서 찾은 곳 (글자 구간)
    matches: Vec<(usize, usize)>,
    /// 보기 모드: 미리보기에서 찾은 곳 (조각 번호, 조각 안 순번, 원문 줄)
    shown: Vec<(usize, usize, usize)>,
    /// 지금 가리키는 곳 (`matches` 또는 `shown`의 번호)
    active: Option<usize>,
    /// 찾은 곳 목록을 만든 때의 상태. 달라지면 다시 찾는다.
    stamp: u64,
    /// 검색어·옵션·문서가 같은지 (같으면 화면을 옮기지 않는다)
    query_stamp: u64,
    /// 다시 찾을 때 이 글자 위치부터 이어 간다 (바꾼 직후, 찾기를 연 직후)
    anchor: Option<usize>,
    /// 편집 영역에서 선택해 둘 구간
    select: Option<(usize, usize)>,
    /// 편집 영역을 지금 가리키는 곳으로 한 번 옮길지
    reveal: bool,

    /// 폴더 전체에서 찾은 곳
    hits: Vec<find::Hit>,
    rows: Vec<HitRow>,
    /// 결과를 만든 검색어와 옵션
    hits_query: String,
    hits_case: bool,
    /// 한도를 넘어 잘라 냈는지
    hits_cut: bool,
    hits_open: bool,
    /// 결과 칸에서 선택한 곳 (`hits`의 번호)
    hits_sel: usize,
    /// 방향키가 결과 칸으로 가는 상태인지
    hits_focus: bool,
    hits_scroll: bool,
    hits_rect: Option<egui::Rect>,
    /// 결과를 눌러 연 문서에서 가리킬 곳 (경로, 글자 위치, 줄)
    jump: Option<(String, usize, usize)>,
}

struct Viewer {
    root: PathBuf,
    /// 열어 둔 폴더가 없다 (빈 화면)
    closed: bool,
    files: Vec<String>,
    /// 목록에 함께 보여 줄 빈 폴더
    empty_dirs: Vec<String>,
    /// 목록에서 한 번 펼쳐 보여 줄 경로
    expand: Option<String>,
    /// 펼쳐 둔 폴더 (루트 기준 경로)
    open_dirs: HashSet<String>,
    /// 지난 실행에서 저장해 둔 (루트, 펼쳐 둔 폴더)
    saved_open: Option<(String, HashSet<String>)>,
    /// 목록에서 선택한 항목 (경로, 폴더인지)
    selected: Option<(String, bool)>,
    /// 방향키가 목록으로 가는 상태인지
    tree_focus: bool,
    /// 선택한 항목이 보이도록 목록을 한 번 스크롤할지
    scroll_to_selected: bool,
    /// 위쪽 줄 오른쪽(버튼·알림)이 차지한 폭. 전체 경로를 줄일 때 쓴다.
    top_right_w: f32,
    tree: doc::Dir,
    sig: u64,
    titles: HashMap<String, String>,

    current: Option<String>,
    history: Vec<String>,
    hist_idx: usize,
    mtime: Option<SystemTime>,
    /// 디스크에 있는 현재 문서 (줄바꿈은 \n으로 맞춤)
    source: String,
    crlf: bool,

    frontmatter: doc::Frontmatter,
    segments: Vec<Segment>,
    /// 조각마다 본문에서 시작하는 줄 (0부터)
    seg_lines: Vec<usize>,
    /// 본문(프론트매터 뒤)이 원문의 몇 번째 줄에서 시작하는지
    body_line0: usize,
    broken: Vec<String>,
    rendered_hash: u64,
    error: Option<String>,
    /// 위쪽 줄 알림 (문구, 오류인지)
    notice: Option<(String, bool)>,

    editing: bool,
    buffer: String,
    /// 저장하지 않은 변경이 있는데 파일이 밖에서 바뀜
    conflict: bool,
    cursor: Option<(usize, usize)>,
    set_cursor: Option<usize>,
    /// Ctrl+Enter를 받았고 아직 줄바꿈을 넣지 않음 (편집 영역이 이번 입력을 반영한 뒤에 넣는다)
    pending_break: bool,
    /// 한글처럼 조합해서 쓰는 글자가 아직 확정되지 않음
    composing: bool,
    /// Ctrl+K를 받았고 아직 링크 고르기를 열지 않음 (줄바꿈과 같은 이유로 입력을 반영한 뒤에 연다)
    pending_link: bool,
    focus_editor: bool,
    edit_after_nav: Option<String>,
    find: Find,

    confirm: Option<Action>,
    picker: Option<Picker>,
    new_doc: Option<NewDocForm>,
    import: Option<ImportForm>,
    image_form: Option<ImageForm>,
    name_form: Option<NameForm>,
    delete_form: Option<DeleteForm>,
    settings_open: bool,
    allow_close: bool,

    /// 끌어서 크기를 바꾸는 중인 이미지 (본문 줄, 크기)
    resizing: Option<(usize, egui::Vec2)>,
    /// 이번 프레임에 확정된 크기 변경 (본문 줄, 크기. `None`이면 원본 크기로)
    resized: Option<(usize, doc::ImageSize)>,
    outside_image: OutsideImage,
    /// 이미지를 복사할 폴더 (문서가 있는 폴더 기준)
    image_folder: String,
    image_folder_draft: String,

    /// 설정에서 고른 언어 (시스템 기본 / 한국어 / English)
    lang_choice: lang::Choice,
    filter: String,
    dark: bool,
    /// 편집 화면에서 편집 영역이 차지하는 비율 (0~1)
    split: f32,
    cache: CommonMarkCache,
    last_poll: Instant,
    reveal_current: bool,
    scroll_to_top: bool,
    /// 편집 화면의 편집 칸과 미리보기를 다음에 그릴 때 맨 위로 되돌린다. 문서를 열 때 세운다.
    /// (두 칸의 스크롤 위치는 egui가 기억하므로, 되돌리지 않으면 앞 문서나 지난 실행의 위치에서 시작한다)
    editor_to_top: bool,
    preview_to_top: bool,
    /// 편집 칸과 미리보기의 세로 스크롤 위치 (점검에서 읽는다)
    pane_scroll: [f32; 2],
    /// 화면 맨 위에 보이는 원문 줄: 본문(보기 화면이나 미리보기)과 편집 칸
    body_line: Option<usize>,
    edit_line: Option<usize>,
    /// 보기와 편집을 오갈 때 맨 위에 맞출 줄: 편집 칸, 본문(줄, 남은 프레임 수)
    sync_editor: Option<usize>,
    sync_body: Option<(usize, u8)>,
    /// 마지막으로 브라우저에 넘긴 주소 (점검용)
    web_opened: Option<String>,
    /// 새로고침을 마친 때 (잠깐 알려 준다)
    refreshed: Option<Instant>,
    /// 이미지가 있는 원문 줄마다 마지막으로 그린 크기. 다시 읽는 동안 그만큼 자리를 비워 둔다.
    image_sizes: HashMap<usize, egui::Vec2>,
    /// 편집 칸의 커서 줄에 맞춰 미리보기를 옮긴다 (설정)
    follow_cursor: bool,
    /// 지난 프레임에 커서가 있던 줄(문서 전체 기준). 문서를 열거나 편집을 시작하면 비운다:
    /// 처음 본 줄은 기준으로만 삼아, 열자마자 미리보기가 움직이지 않게 한다.
    follow_line: Option<usize>,
    /// 커서 줄이 바뀌어 이번에 미리보기를 맞춰야 한다
    follow_pending: bool,
    /// 미리보기를 마지막으로 옮긴 때 (표시를 잠깐 밝히는 데 쓴다)
    follow_flash: Option<Instant>,
    /// 커서 줄에 해당하는 미리보기 세로 범위와 보이는 범위: [줄 위, 줄 아래, 화면 위, 화면 아래].
    /// 본문 맨 위를 0으로 한 값이다 (점검에서 읽는다).
    follow_view: Option<[f32; 4]>,
    last_title: String,
}

impl Viewer {
    fn new(cc: &eframe::CreationContext<'_>, target: Option<PathBuf>) -> Self {
        setup_fonts(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let dark = cc
            .storage
            .and_then(|s| s.get_string("theme"))
            .map(|t| t == "dark")
            .unwrap_or_else(|| cc.egui_ctx.theme() == egui::Theme::Dark);
        cc.egui_ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });

        let split = cc.storage.and_then(|s| s.get_string("split")).and_then(|s| s.parse().ok()).unwrap_or(0.5);

        // 따로 끄지 않았으면 켠다
        let follow_cursor = cc.storage.and_then(|s| s.get_string("follow_cursor")).is_none_or(|v| v != "off");
        let outside_image = OutsideImage::from_key(&cc.storage.and_then(|s| s.get_string("outside_image")).unwrap_or_default());
        let image_folder = cc
            .storage
            .and_then(|s| s.get_string("image_folder"))
            .and_then(|f| doc::validate_folder(&f).ok())
            .unwrap_or_else(|| "images".into());

        let saved_open = cc.storage.and_then(|s| Some((s.get_string("tree_root")?, s.get_string("tree_open")?.lines().map(String::from).collect())));

        let lang_choice = lang::Choice::from_key(&cc.storage.and_then(|s| s.get_string("lang")).unwrap_or_default());
        lang::set(lang_choice.resolve());

        let mut v = Viewer {
            root: PathBuf::new(),
            closed: true,
            files: Vec::new(),
            empty_dirs: Vec::new(),
            expand: None,
            open_dirs: HashSet::new(),
            saved_open,
            selected: None,
            tree_focus: false,
            scroll_to_selected: false,
            top_right_w: 0.0,
            tree: doc::Dir::default(),
            sig: 0,
            titles: HashMap::new(),
            current: None,
            history: Vec::new(),
            hist_idx: 0,
            mtime: None,
            source: String::new(),
            crlf: false,
            frontmatter: Vec::new(),
            segments: Vec::new(),
            seg_lines: Vec::new(),
            body_line0: 0,
            broken: Vec::new(),
            rendered_hash: 0,
            error: None,
            notice: None,
            editing: false,
            buffer: String::new(),
            conflict: false,
            cursor: None,
            set_cursor: None,
            pending_break: false,
            composing: false,
            pending_link: false,
            focus_editor: false,
            find: Find::default(),
            edit_after_nav: None,
            confirm: None,
            picker: None,
            new_doc: None,
            import: None,
            image_form: None,
            name_form: None,
            delete_form: None,
            settings_open: false,
            allow_close: false,
            resizing: None,
            resized: None,
            outside_image,
            image_folder_draft: image_folder.clone(),
            image_folder,
            lang_choice,
            filter: String::new(),
            dark,
            split,
            cache: CommonMarkCache::default(),
            last_poll: Instant::now(),
            reveal_current: true,
            scroll_to_top: true,
            editor_to_top: true,
            preview_to_top: true,
            pane_scroll: [0.0; 2],
            body_line: None,
            edit_line: None,
            sync_editor: None,
            sync_body: None,
            web_opened: None,
            refreshed: None,
            image_sizes: HashMap::new(),
            follow_cursor,
            follow_line: None,
            follow_pending: false,
            follow_flash: None,
            follow_view: None,
            last_title: String::new(),
        };
        // 받은 것이 없으면 지난번에 열어 둔 폴더를 다시 연다. 그것도 없거나 사라졌으면 빈 화면으로 시작한다.
        let last = cc.storage.and_then(|s| s.get_string("last_folder")).filter(|p| !p.is_empty()).map(PathBuf::from).filter(|p| p.is_dir());
        if let Some(start) = target.or(last) {
            v.open_target(&start);
        }
        v
    }

    // ------------------------------------------------------------------
    // 문서 열기·이동

    fn is_dirty(&self) -> bool {
        self.editing && self.buffer != self.source
    }

    /// 저장하지 않은 변경이 있으면 먼저 묻고, 없으면 바로 한다.
    fn request(&mut self, action: Action) {
        if self.is_dirty() {
            self.confirm = Some(action);
        } else {
            self.perform(action);
        }
    }

    fn perform(&mut self, action: Action) {
        match action {
            Action::Navigate(p) => self.navigate(p),
            Action::History(d) => self.go_history(d),
            Action::OpenTarget(p) => self.open_target(&p),
            Action::ExitEdit => {
                self.editing = false;
                self.conflict = false;
                self.buffer.clear();
                self.render_source();
                // 편집 칸에서 보던 줄을 보기 화면 맨 위에 맞춘다
                self.sync_editor = None;
                self.sync_body = self.edit_line.map(|line| (line, 2));
            }
            Action::CloseFolder => self.close_folder(),
            Action::Close => self.allow_close = true,
        }
    }

    /// 열어 둔 폴더를 닫고 빈 화면으로 돌아간다. 펼쳐 둔 폴더는 같은 폴더를 다시 열 때를 위해 남겨 둔다.
    fn close_folder(&mut self) {
        self.find = Find::default();
        self.closed = true;
        self.editing = false;
        self.conflict = false;
        self.buffer.clear();
        self.source.clear();
        self.current = None;
        self.history.clear();
        self.hist_idx = 0;
        self.files.clear();
        self.empty_dirs.clear();
        self.tree = doc::Dir::default();
        self.titles.clear();
        self.segments.clear();
        self.frontmatter.clear();
        self.broken.clear();
        self.error = None;
        self.notice = None;
        self.selected = None;
        self.tree_focus = false;
        self.filter.clear();
        self.name_form = None;
    }

    /// 폴더나 .md 파일을 연다. 파일이면 그 파일이 든 프로젝트를 루트로 삼고 그 문서를 보여 준다.
    fn open_target(&mut self, target: &Path) {
        let target = std::fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
        let (root, file) = if target.is_file() {
            if !target.extension().is_some_and(|e| e.eq_ignore_ascii_case("md")) {
                self.notice = Some((trf!(".md 파일이 아닙니다: {}", "Not an .md file: {}", doc::plain_path(&target).replace('/', "\\")), true));
                return;
            }
            (doc::find_root(target.parent().unwrap_or(&target)), Some(target.clone()))
        } else if target.is_dir() {
            (doc::find_root(&target), None)
        } else {
            self.notice = Some((trf!("열 수 없습니다: {}", "Cannot open: {}", doc::plain_path(&target).replace('/', "\\")), true));
            return;
        };
        if self.root != root {
            // 지난번에 같은 폴더를 열었으면 그때 펼쳐 둔 대로, 아니면 wiki만 펼친다
            let key = root.to_string_lossy();
            self.open_dirs = match &self.saved_open {
                Some((r, set)) if *r == key => set.clone(),
                _ => HashSet::from(["wiki".to_string()]),
            };
            self.selected = None;
        }
        self.root = root;
        self.closed = false;
        self.history.clear();
        self.hist_idx = 0;
        self.current = None;
        self.rescan();

        let first = file
            .and_then(|f| f.strip_prefix(&self.root).ok().map(|r| r.to_string_lossy().replace('\\', "/")))
            .or_else(|| self.files.iter().find(|f| *f == "wiki/index.md").cloned())
            .or_else(|| self.files.first().cloned());
        match first {
            Some(f) => self.navigate(f),
            None => {
                self.segments.clear();
                self.frontmatter.clear();
                self.editing = false;
                self.error = Some(tr("md 파일이 없습니다.", "No md files here.").into());
            }
        }
    }

    fn rescan(&mut self) {
        self.files = doc::list_md(&self.root);
        self.empty_dirs = doc::list_empty_dirs(&self.root);
        self.tree = doc::build_tree_with(&self.files, &self.empty_dirs);
        self.sig = tree_signature(&self.root, &self.files, &self.empty_dirs);
        self.titles = self
            .files
            .iter()
            .filter_map(|f| {
                let text = std::fs::read_to_string(self.root.join(f)).ok()?;
                Some((f.clone(), doc::first_heading(&text)?))
            })
            .collect();
    }

    /// 새 문서로 이동하고 방문 기록에 남긴다.
    fn navigate(&mut self, path: String) {
        if self.current.as_deref() == Some(path.as_str()) {
            self.check_edit_after_nav();
            return;
        }
        self.history.truncate(self.hist_idx + usize::from(!self.history.is_empty()));
        self.history.push(path.clone());
        self.hist_idx = self.history.len() - 1;
        self.show_doc(path);
    }

    fn go_history(&mut self, delta: isize) {
        let idx = self.hist_idx as isize + delta;
        if idx >= 0 && (idx as usize) < self.history.len() {
            self.hist_idx = idx as usize;
            self.show_doc(self.history[self.hist_idx].clone());
        }
    }

    fn show_doc(&mut self, path: String) {
        self.selected = Some((path.clone(), false));
        self.current = Some(path);
        self.conflict = false;
        self.load_current();
        self.cache = CommonMarkCache::default();
        self.find.stamp = 0;
        self.reveal_current = true;
        self.scroll_to_top = true;
        self.editor_to_top = true;
        self.preview_to_top = true;
        self.follow_line = None;
        self.body_line = None;
        self.edit_line = None;
        self.sync_editor = None;
        self.sync_body = None;
        self.image_sizes.clear();
        self.notice = None;
        self.check_edit_after_nav();
    }

    fn check_edit_after_nav(&mut self) {
        if self.edit_after_nav.is_some() && self.edit_after_nav == self.current {
            self.edit_after_nav = None;
            self.start_edit();
        }
    }

    /// 현재 문서를 디스크에서 다시 읽는다. 편집 중이면 편집 내용도 디스크 내용으로 바꾼다.
    fn load_current(&mut self) {
        let Some(cur) = self.current.clone() else { return };
        let full = self.root.join(&cur);
        self.mtime = std::fs::metadata(&full).and_then(|m| m.modified()).ok();
        match std::fs::read(&full) {
            Ok(bytes) => {
                let (text, crlf) = doc::normalize_newlines(&String::from_utf8_lossy(&bytes));
                self.source = text;
                self.crlf = crlf;
                self.error = None;
            }
            Err(e) => {
                self.source.clear();
                self.error = Some(trf!("읽을 수 없습니다: {cur} ({e})", "Cannot read: {cur} ({e})"));
                self.editing = false;
            }
        }
        if self.editing {
            self.buffer = self.source.clone();
        }
        self.render_source();
    }

    fn render_source(&mut self) {
        let text = std::mem::take(&mut self.source);
        self.render_text(&text);
        self.source = text;
    }

    /// 본문을 미리보기용 조각으로 나눈다. 내용이 같으면 다시 하지 않는다.
    fn render_text(&mut self, text: &str) {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut h);
        self.current.hash(&mut h);
        self.files.len().hash(&mut h);
        let hash = h.finish();
        if hash == self.rendered_hash {
            return;
        }
        self.rendered_hash = hash;
        let cur = self.current.clone().unwrap_or_default();
        let (fm, body) = doc::split_frontmatter(text);
        self.frontmatter = fm;
        self.body_line0 = text[..text.len() - body.len()].matches('\n').count();
        (self.seg_lines, self.segments) = doc::split_segments_lines(body).into_iter().unzip();
        // 미리보기 라이브러리는 블록 위치를 폭이 바뀔 때만 다시 잰다. 글이 바뀌었으니 다시 재게 비운다
        // (커서 줄을 미리보기 위치로 옮길 때 쓴다).
        for i in 0..self.segments.len() {
            viewer_cache(&mut self.cache, &segment_id(i)).split_points.clear();
        }
        self.broken = doc::link_targets(body)
            .into_iter()
            .filter_map(|t| match doc::resolve_link(&cur, &t) {
                Link::Doc(p) if !self.files.contains(&p) => Some(p),
                _ => None,
            })
            .collect();
        self.broken.sort();
        self.broken.dedup();
    }

    /// 새로고침(F5): 폴더 목록, 지금 문서, 이미지, 폴더 찾기 결과를 모두 새로 읽는다.
    /// 저장하지 않은 글은 건드리지 않는다. 그 문서가 밖에서도 바뀌었으면 충돌 안내 줄에서 고르게 한다.
    fn refresh(&mut self, ctx: &egui::Context) {
        if self.closed {
            return;
        }
        self.last_poll = Instant::now();
        ctx.forget_all_images();
        self.rescan();
        self.rendered_hash = 0;
        if self.is_dirty() {
            let on_disk = self.current.as_ref().and_then(|c| std::fs::metadata(self.root.join(c)).and_then(|m| m.modified()).ok());
            if on_disk != self.mtime {
                self.conflict = true;
            }
        } else {
            self.load_current();
        }
        self.refresh_hits();
        if self.root.is_dir() {
            self.refreshed = Some(Instant::now());
        } else {
            self.refreshed = None;
            self.notice = Some((tr("연 폴더를 찾을 수 없습니다", "The open folder cannot be found").into(), true));
        }
    }

    /// 1초마다 파일 목록과 현재 문서가 바뀌었는지 본다.
    fn poll(&mut self) {
        if self.closed || self.last_poll.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last_poll = Instant::now();
        let files = doc::list_md(&self.root);
        let sig = tree_signature(&self.root, &files, &doc::list_empty_dirs(&self.root));
        if sig != self.sig {
            self.rescan();
            self.rendered_hash = 0;
            if !self.editing {
                self.render_source();
            }
        }
        if let Some(cur) = &self.current {
            let m = std::fs::metadata(self.root.join(cur)).and_then(|m| m.modified()).ok();
            if m != self.mtime {
                if self.is_dirty() {
                    self.conflict = true;
                } else {
                    self.load_current();
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // 편집

    fn start_edit(&mut self) {
        if self.current.is_none() || self.error.is_some() {
            return;
        }
        // 보기 화면에서 보던 줄을 편집 칸과 미리보기 맨 위에 맞춘다
        if let Some(line) = self.body_line.filter(|_| !self.editing) {
            self.sync_editor = Some(line);
            self.sync_body = Some((line, 2));
        }
        self.editing = true;
        self.conflict = false;
        self.buffer = self.source.clone();
        self.focus_editor = true;
        self.follow_line = None;
        self.follow_pending = false;
    }

    /// 저장한다. 밖에서 바뀐 파일은 `force` 없이는 덮어쓰지 않는다.
    fn save(&mut self, force: bool) -> bool {
        let Some(cur) = self.current.clone() else { return false };
        if !self.editing {
            return true;
        }
        let full = self.root.join(&cur);
        let disk = std::fs::metadata(&full).and_then(|m| m.modified()).ok();
        if disk != self.mtime && !force {
            self.conflict = true;
            return false;
        }
        match doc::atomic_write(&full, &doc::to_disk(&self.buffer, self.crlf)) {
            Ok(()) => {
                self.source = self.buffer.clone();
                self.mtime = std::fs::metadata(&full).and_then(|m| m.modified()).ok();
                self.conflict = false;
                self.notice = Some((tr("저장했습니다", "Saved").into(), false));
                if let Some(h) = doc::first_heading(&self.source) {
                    self.titles.insert(cur, h);
                }
                true
            }
            Err(e) => {
                self.notice = Some((trf!("저장하지 못했습니다: {e}", "Could not save: {e}"), true));
                false
            }
        }
    }

    /// `selection`이 참이면 구간의 글자를 링크 이름으로 쓴다 (`[[`로 열 때는 거짓).
    fn open_picker(&mut self, range: (usize, usize), selection: bool) {
        let label = if selection { doc::char_slice(&self.buffer, range.0, range.1).to_string() } else { String::new() };
        self.picker = Some(Picker { query: String::new(), range, label, sel: 0, focus: true });
    }

    fn insert_link(&mut self, target: &str) {
        let Some(p) = self.picker.take() else { return };
        let cur = self.current.clone().unwrap_or_default();
        let text = if p.label.trim().is_empty() {
            self.titles.get(target).cloned().unwrap_or_else(|| doc::file_stem(target).to_string())
        } else {
            p.label.clone()
        };
        let link = doc::make_link(&text, &cur, target);
        let after = doc::replace_chars(&mut self.buffer, p.range.0, p.range.1, &link);
        self.set_cursor = Some(after);
    }

    fn open_new_doc(&mut self, folder: &str, name: &str, intro: Option<String>) {
        self.new_doc = Some(NewDocForm {
            intro,
            folder: folder.to_string(),
            name: name.to_string(),
            use_template: true,
            error: None,
            focus: true,
        });
    }

    fn create_doc(&mut self) {
        let Some(form) = self.new_doc.as_mut() else { return };
        let result = (|| -> Result<String, String> {
            let folder = doc::validate_folder(&form.folder)?;
            let name = doc::validate_name(&form.name)?;
            let dir = self.root.join(&folder);
            std::fs::create_dir_all(&dir).map_err(|e| trf!("폴더를 만들 수 없습니다: {e}", "Cannot create folder: {e}"))?;
            let path = dir.join(&name);
            let template = dir.join("_template.md");
            let content = if form.use_template && template.is_file() {
                let t = std::fs::read_to_string(&template).map_err(|e| e.to_string())?;
                doc::apply_template(&t, &doc::today())
            } else {
                format!("# {}\n\n", doc::file_stem(&name))
            };
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { tr("이미 있는 파일입니다.", "That file already exists.").to_string() } else { e.to_string() })?;
            f.write_all(content.as_bytes()).map_err(|e| e.to_string())?;
            Ok(if folder.is_empty() { name } else { format!("{folder}/{name}") })
        })();
        match result {
            Ok(rel) => {
                self.new_doc = None;
                self.rescan();
                self.edit_after_nav = Some(rel.clone());
                self.notice = Some((trf!("새 문서를 만들었습니다: {rel}", "Created: {rel}"), false));
                self.request(Action::Navigate(rel));
            }
            Err(e) => form.error = Some(e),
        }
    }

    fn pick_open_file(&mut self) {
        let mut dialog = rfd::FileDialog::new().add_filter("Markdown", &["md"]);
        if !self.closed {
            dialog = dialog.set_directory(&self.root);
        }
        if let Some(p) = dialog.pick_file() {
            self.request(Action::OpenTarget(p));
        }
    }

    fn pick_open_folder(&mut self) {
        let mut dialog = rfd::FileDialog::new();
        if !self.closed {
            dialog = dialog.set_directory(&self.root);
        }
        if let Some(p) = dialog.pick_folder() {
            self.request(Action::OpenTarget(p));
        }
    }

    fn pick_import(&mut self) {
        if let Some(files) = rfd::FileDialog::new().add_filter("Markdown", &["md"]).set_title(tr("프로젝트로 가져올 md 파일", "md files to import into the project")).pick_files() {
            let folder = if self.root.join("raw").is_dir() {
                "raw".to_string()
            } else {
                doc::dir_of(self.current.as_deref().unwrap_or("")).to_string()
            };
            self.import = Some(ImportForm { sources: files, folder, error: None });
        }
    }

    fn do_import(&mut self) {
        let Some(form) = self.import.as_mut() else { return };
        let folder = match doc::validate_folder(&form.folder) {
            Ok(f) => f,
            Err(e) => {
                form.error = Some(e);
                return;
            }
        };
        let dir = self.root.join(&folder);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            form.error = Some(trf!("폴더를 만들 수 없습니다: {e}", "Cannot create folder: {e}"));
            return;
        }
        let root = std::fs::canonicalize(&self.root).unwrap_or_else(|_| self.root.clone());
        let (mut copied, mut inside, mut failed) = (Vec::new(), 0, Vec::new());
        for src in &form.sources {
            if std::fs::canonicalize(src).is_ok_and(|s| s.starts_with(&root)) {
                inside += 1;
                continue;
            }
            let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let name = doc::validate_name(&name).unwrap_or_else(|_| tr("가져온 문서.md", "Imported.md").into());
            let dest = doc::unique_path(&dir, &name);
            match std::fs::copy(src, &dest) {
                Ok(_) => copied.push(dest),
                Err(e) => failed.push(format!("{name} ({e})")),
            }
        }
        self.import = None;
        self.rescan();
        let mut msg = trf!("{}개를 가져왔습니다 ({}/)", "Imported {} file(s) into {}/", copied.len(), if folder.is_empty() { "." } else { &folder });
        if inside > 0 {
            msg += &trf!(", 이미 프로젝트 안에 있는 {inside}개는 건너뜀", ", skipped {inside} already in the project");
        }
        if !failed.is_empty() {
            msg += &trf!(", 실패: {}", ", failed: {}", failed.join(", "));
        }
        let first = copied.first().and_then(|p| p.strip_prefix(&self.root).ok()).map(|r| r.to_string_lossy().replace('\\', "/"));
        if let Some(rel) = first {
            self.request(Action::Navigate(rel));
        }
        self.notice = Some((msg, !failed.is_empty()));
    }

    // ------------------------------------------------------------------
    // 이미지 넣기

    fn pick_images(&mut self) {
        if let Some(files) = rfd::FileDialog::new().add_filter(tr("이미지", "Images"), doc::IMAGE_EXTS).set_title(tr("문서에 넣을 이미지", "Images to insert")).pick_files() {
            self.insert_images(files);
        }
    }

    /// 설정의 폴더 이름을 현재 문서 기준으로 풀어 쓴, 이미지를 복사할 폴더 (프로젝트 기준)
    fn default_image_folder(&self) -> String {
        let dir = doc::dir_of(self.current.as_deref().unwrap_or(""));
        [dir, self.image_folder.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("/")
    }

    /// 이미지 파일을 커서 자리에 넣는다. 프로젝트 밖의 파일은 설정에 따라 묻거나, 복사하거나, 원래 경로로 링크한다.
    fn insert_images(&mut self, paths: Vec<PathBuf>) {
        if !self.editing || self.current.is_none() {
            self.notice = Some((tr("이미지는 편집 모드(Ctrl+E)에서 넣을 수 있습니다.", "Images can be inserted in edit mode (Ctrl+E).").into(), false));
            return;
        }
        let outside: Vec<String> =
            paths.iter().filter(|p| doc::path_in_root(&self.root, p).is_none()).map(|p| doc::plain_path(p)).collect();
        let folder = self.default_image_folder();
        if self.outside_image == OutsideImage::Ask && !outside.is_empty() {
            self.image_form = Some(ImageForm { paths, outside, folder, remember: false, error: None });
        } else if let Err(e) = self.place_images(&paths, self.outside_image != OutsideImage::Keep, &folder) {
            self.notice = Some((e, true));
        }
    }

    /// 이미지 링크를 만들어 넣는다. 프로젝트 안의 파일은 상대 경로로 링크하고,
    /// 밖의 파일은 `copy`면 `folder`(프로젝트 기준)로 복사해 링크하고 아니면 원래 경로로 링크한다.
    fn place_images(&mut self, paths: &[PathBuf], copy: bool, folder: &str) -> Result<(), String> {
        let cur = self.current.clone().ok_or(tr("열린 문서가 없습니다.", "No document is open."))?;
        let folder = doc::validate_folder(folder)?;
        let dir = self.root.join(&folder);
        let (mut lines, mut copied, mut failed) = (Vec::new(), 0, Vec::new());
        for p in paths {
            let dest = if let Some(rel) = doc::path_in_root(&self.root, p) {
                doc::relative_path(&cur, &rel)
            } else if copy {
                match doc::copy_into(p, &dir) {
                    Ok((placed, new)) => {
                        copied += new as usize;
                        let name = placed.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let rel = if folder.is_empty() { name } else { format!("{folder}/{name}") };
                        doc::relative_path(&cur, &rel)
                    }
                    Err(e) => {
                        failed.push(format!("{} ({e})", doc::plain_path(p)));
                        continue;
                    }
                }
            } else {
                doc::plain_path(p)
            };
            let alt = p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            lines.push(doc::image_markdown(&alt, &dest));
        }
        if !lines.is_empty() {
            let (a, b) = self.cursor.unwrap_or_else(|| {
                let n = self.buffer.chars().count();
                (n, n)
            });
            self.set_cursor = Some(doc::insert_block(&mut self.buffer, a, b, &lines.join("\n\n")));
        }
        let mut msg = trf!("이미지 {}개를 넣었습니다", "Inserted {} image(s)", lines.len());
        if copied > 0 {
            msg += &trf!(" ({copied}개를 {}/ 로 복사)", " (copied {copied} to {}/)", if folder.is_empty() { "." } else { &folder });
        }
        if !failed.is_empty() {
            msg += &trf!(", 복사 실패: {}", ", copy failed: {}", failed.join(", "));
        }
        self.notice = Some((msg, !failed.is_empty()));
        Ok(())
    }

    // ------------------------------------------------------------------
    // 입력

    fn handle_input(&mut self, ctx: &egui::Context) {
        let dialog_open = self.confirm.is_some()
            || self.picker.is_some()
            || self.new_doc.is_some()
            || self.import.is_some()
            || self.image_form.is_some()
            || self.name_form.is_some()
            || self.delete_form.is_some()
            || self.settings_open;
        let shortcut = |key| egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, key);
        let (hard_break, edit, save, link, new, open) = ctx.input_mut(|i| {
            (
                i.consume_shortcut(&shortcut(egui::Key::Enter)),
                i.consume_shortcut(&shortcut(egui::Key::E)),
                i.consume_shortcut(&shortcut(egui::Key::S)),
                i.consume_shortcut(&shortcut(egui::Key::K)),
                i.consume_shortcut(&shortcut(egui::Key::N)),
                i.consume_shortcut(&shortcut(egui::Key::O)),
            )
        });
        let (find_folder, find, replace, find_prev, find_next) = ctx.input_mut(|i| {
            (
                i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::F)),
                i.consume_shortcut(&shortcut(egui::Key::F)),
                i.consume_shortcut(&shortcut(egui::Key::H)),
                i.consume_key(egui::Modifiers::SHIFT, egui::Key::F3),
                i.consume_key(egui::Modifiers::NONE, egui::Key::F3),
            )
        });
        // 누르고 있는 동안 되풀이되는 입력은 세지 않는다
        let refresh = ctx.input(|i| {
            i.events.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::F5, pressed: true, repeat: false, modifiers, .. } if modifiers.is_none()))
        });
        let (rename, back, fwd, dropped) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::F2),
                i.pointer.button_pressed(egui::PointerButton::Extra1)
                    || (i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft)),
                i.pointer.button_pressed(egui::PointerButton::Extra2)
                    || (i.modifiers.alt && i.key_pressed(egui::Key::ArrowRight)),
                i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect::<Vec<_>>(),
            )
        });
        ctx.input(|i| {
            for e in &i.events {
                match e {
                    egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => self.composing = !text.is_empty(),
                    egui::Event::Ime(egui::ImeEvent::Commit(_)) => self.composing = false,
                    _ => {}
                }
            }
        });
        if !self.editing {
            self.composing = false;
            self.pending_break = false;
            self.pending_link = false;
        }
        if save && self.editing {
            self.save(false);
        }
        if dialog_open {
            return;
        }
        if self.closed {
            // 연 폴더가 없으면 여는 동작만 받는다
            if open {
                self.pick_open_file();
            }
            if let Some(p) = dropped.into_iter().next() {
                self.open_target(&p);
            }
            return;
        }
        if refresh {
            self.refresh(ctx);
        }
        if edit {
            self.toggle_edit();
        }
        if hard_break && self.editing {
            self.pending_break = true;
        }
        if link && self.editing {
            self.pending_link = true;
        }
        if find || find_folder {
            self.find.folder = find_folder;
        }
        self.find_keys(ctx, find || find_folder, replace, find_prev, find_next);
        if new {
            let folder = doc::dir_of(self.current.as_deref().unwrap_or("")).to_string();
            self.open_new_doc(&folder, "", None);
        }
        // 목록을 누른 뒤에는 방향키가 목록으로 간다 (글자를 입력하는 중에는 아니다)
        let tree_keys = self.tree_focus && !ctx.text_edit_focused() && !(self.find.hits_open && self.find.hits_focus);
        if tree_keys {
            use doc::TreeKey;
            let moves = [
                (egui::Key::ArrowUp, TreeKey::Up),
                (egui::Key::ArrowDown, TreeKey::Down),
                (egui::Key::ArrowLeft, TreeKey::Left),
                (egui::Key::ArrowRight, TreeKey::Right),
                (egui::Key::Home, TreeKey::Home),
                (egui::Key::End, TreeKey::End),
            ];
            let (pressed, enter, delete) = ctx.input_mut(|i| {
                (
                    moves.map(|(k, m)| i.consume_key(egui::Modifiers::NONE, k).then_some(m)),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Delete),
                )
            });
            for m in pressed.into_iter().flatten() {
                self.tree_key(m);
            }
            if enter {
                self.tree_enter();
            }
            if delete {
                if let Some((p, d)) = self.selected.clone() {
                    self.open_delete(p, d);
                }
            }
        }
        if rename {
            // 목록을 쓰는 중이면 선택한 항목, 아니면 열려 있는 문서
            match self.selected.clone().filter(|_| tree_keys) {
                Some((p, d)) => self.start_rename(p, d, false),
                None => {
                    if let Some(cur) = self.current.clone() {
                        self.start_rename(cur, false, false);
                    }
                }
            }
        }
        if open {
            self.pick_open_file();
        }
        if back {
            self.request(Action::History(-1));
        }
        if fwd {
            self.request(Action::History(1));
        }
        // 이미지 파일을 끌어다 놓으면 문서에 넣고, 그 밖의 것(폴더, .md)은 연다.
        let images: Vec<PathBuf> = dropped.iter().filter(|p| doc::is_image(p)).cloned().collect();
        if !images.is_empty() {
            self.insert_images(images);
        } else if let Some(p) = dropped.into_iter().next() {
            self.request(Action::OpenTarget(p));
        }
    }

    // ------------------------------------------------------------------
    // 찾기·바꾸기

    /// 찾기 줄을 연다. `replace`면 바꾸기 줄도 열고, 보기 모드였으면 편집 모드로 넘어간다.
    fn open_find(&mut self, replace: bool) {
        if replace {
            if !self.editing {
                self.start_edit();
                self.focus_editor = false;
            }
            self.find.replace = self.editing;
        }
        if self.editing {
            if let Some((p, s)) = self.cursor {
                let (a, b) = (p.min(s), p.max(s));
                // 선택해 둔 글이 한 줄이면 검색어로 쓴다
                let picked = doc::char_slice(&self.buffer, a, b);
                if b > a && b - a <= 200 && !picked.contains('\n') {
                    self.find.query = picked.to_string();
                }
                self.find.anchor = Some(a);
            }
        }
        self.find.open = true;
        self.find.focus = true;
        self.find.stamp = 0;
    }

    /// 찾기 줄을 닫는다. 폴더 전체 결과 칸은 따로 닫을 때까지 남는다.
    fn close_find(&mut self) {
        if self.editing {
            self.find.select = self.find.active.and_then(|a| self.find.matches.get(a)).copied();
            self.focus_editor = true;
        }
        self.find.open = false;
        self.find.stamp = 0;
    }

    fn find_count(&self) -> usize {
        if self.editing { self.find.matches.len() } else { self.find.shown.len() }
    }

    fn find_keys(&mut self, ctx: &egui::Context, find: bool, replace: bool, prev: bool, next: bool) {
        if find {
            self.open_find(false);
        }
        if replace {
            self.open_find(true);
        }
        // 결과 칸 밖을 누르면 방향키가 결과 칸으로 가지 않는다
        let outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| self.find.hits_rect.is_none_or(|r| !r.contains(p))));
        if outside {
            self.find.hits_focus = false;
        }
        let focused = ctx.memory(|m| m.focused());
        let in_find = self.find.open && focused == Some(egui::Id::unique(FIND_ID));
        let in_with = self.find.open && focused == Some(egui::Id::unique(REPLACE_ID));
        let list = self.find.hits_open && self.find.hits_focus && !ctx.text_edit_focused();
        if !self.find.open && !list {
            return;
        }
        if prev {
            self.find_step(-1);
        }
        if next {
            self.find_step(1);
        }
        // 바꾸기 줄이 보이면 Tab으로 찾기 칸과 바꾸기 칸을 오간다
        let both = self.find.replace && self.editing;
        let (to_with, to_find) = ctx.input_mut(|i| {
            (
                both && in_find && i.consume_key(egui::Modifiers::NONE, egui::Key::Tab),
                both && in_with && (i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab) || i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)),
            )
        });
        if to_with {
            self.find.focus_next = Some(egui::Id::unique(REPLACE_ID));
        }
        if to_find {
            self.find.focus_next = Some(egui::Id::unique(FIND_ID));
        }
        let (shift_enter, enter, down, up, esc) = ctx.input_mut(|i| {
            (
                (in_find || in_with) && i.consume_key(egui::Modifiers::SHIFT, egui::Key::Enter),
                (in_find || in_with || list) && i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                (list || (in_find && self.find.hits_open)) && i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                list && i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        if shift_enter {
            self.find_step(-1);
        }
        if enter {
            if in_with {
                self.find_replace_one();
            } else if list {
                self.open_hit(self.find.hits_sel);
            } else if self.find.folder {
                self.find_in_folder();
            } else {
                self.find_step(1);
            }
        }
        if down {
            if list {
                self.find.hits_sel = (self.find.hits_sel + 1).min(self.find.hits.len().saturating_sub(1));
            } else {
                // 찾기 입력 칸에서 아래 방향키를 누르면 결과 칸으로 내려간다
                ctx.memory_mut(|m| m.surrender_focus(egui::Id::unique(FIND_ID)));
                self.find.hits_focus = true;
                self.tree_focus = false;
            }
            self.find.hits_scroll = true;
        }
        if up {
            self.find.hits_sel = self.find.hits_sel.saturating_sub(1);
            self.find.hits_scroll = true;
        }
        if esc {
            if list {
                self.find.hits_open = false;
                self.find.hits_focus = false;
            } else {
                self.close_find();
            }
        }
    }

    /// 찾은 곳 목록과 미리보기 강조를 지금 문서·검색어에 맞춘다.
    fn find_sync(&mut self) {
        let on = self.find.open && !self.find.query.is_empty() && !self.closed && self.current.is_some() && self.error.is_none();
        if self.editing {
            let buffer = std::mem::take(&mut self.buffer);
            self.render_text(&buffer);
            self.buffer = buffer;
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (on, self.find.case, self.editing, &self.current).hash(&mut h);
        if on {
            self.find.query.hash(&mut h);
        }
        let query_stamp = h.finish();
        self.rendered_hash.hash(&mut h);
        let stamp = h.finish() | 1;
        if stamp == self.find.stamp {
            return;
        }
        let moved = query_stamp != self.find.query_stamp;
        // 어디서부터 이어 갈지: 지금 가리키던 곳
        let old_char = self.find.active.and_then(|a| self.find.matches.get(a)).map(|m| m.0);
        let old_line = self.find.active.and_then(|a| self.find.shown.get(a)).map(|m| m.2);
        self.find.stamp = stamp;
        self.find.query_stamp = query_stamp;
        self.find.matches.clear();
        self.find.shown.clear();
        self.find.active = None;

        // 미리보기 강조. 화면에 보이는 글에서만 찾는다 (링크 주소 같은 것은 빼고).
        let options = if self.find.case { SearchOptions::CASE_SENSITIVE } else { SearchOptions::empty() };
        for (i, seg) in self.segments.iter().enumerate() {
            let md = match seg {
                Segment::Normal(md) | Segment::Pending(md) | Segment::Table(md, _) => md,
                Segment::Image(_) => continue,
            };
            let id = segment_id(i);
            let search = self.cache.search_cache_mut(&id);
            search.search_query = if on { self.find.query.clone() } else { String::new() };
            search.search_options = options;
            self.cache.update_search_matches(&id, md);
            // 어느 곳을 가리킬지는 아래에서 문서 전체를 놓고 정한다
            let search = self.cache.search_cache_mut(&id);
            search.active_match = None;
            search.sync_active_search_range();
            search.take_pending_scroll_to_active_match();
            if on && !self.editing {
                let line0 = self.body_line0 + self.seg_lines.get(i).copied().unwrap_or(0);
                for (k, r) in search.search_ranges().iter().enumerate() {
                    let before = md.get(..r.start).unwrap_or(md);
                    self.find.shown.push((i, k, line0 + before.matches('\n').count()));
                }
            }
        }
        if !on {
            self.find.anchor = None;
            return;
        }
        if self.editing {
            self.find.matches = find::find_all(&self.buffer, &self.find.query, self.find.case);
        }
        let jump = match self.find.jump.take() {
            Some(j) if Some(&j.0) == self.current.as_ref() => Some(j),
            other => {
                self.find.jump = other;
                None
            }
        };
        let anchor = self.find.anchor.take();
        let reveal = moved || jump.is_some() || anchor.is_some();
        let pick = if self.editing {
            let from = jump.map(|j| j.1).or(anchor).or(old_char).or(self.cursor.map(|(p, s)| p.min(s))).unwrap_or(0);
            self.find.matches.iter().position(|m| m.0 >= from)
        } else {
            let from = jump.map(|j| j.2).or(old_line).unwrap_or(0);
            self.find.shown.iter().position(|m| m.2 >= from)
        };
        if self.find_count() > 0 {
            self.find_activate(pick.unwrap_or(0), reveal);
        }
    }

    /// `idx`번째 찾은 곳을 가리킨다. `reveal`이면 그곳이 보이게 화면을 옮긴다.
    fn find_activate(&mut self, idx: usize, reveal: bool) {
        if self.editing {
            if reveal {
                self.find.select = self.find.matches.get(idx).copied();
                self.find.reveal = true;
            }
        } else {
            if let Some(&(seg, _, _)) = self.find.active.and_then(|a| self.find.shown.get(a)) {
                let search = self.cache.search_cache_mut(&segment_id(seg));
                search.active_match = None;
                search.sync_active_search_range();
            }
            if let Some(&(seg, k, _)) = self.find.shown.get(idx) {
                let search = self.cache.search_cache_mut(&segment_id(seg));
                search.active_match = Some(k);
                search.sync_active_search_range();
                if reveal {
                    search.scroll_to_active_search_match();
                }
            }
        }
        self.find.active = Some(idx);
    }

    /// 다음(`1`)이나 이전(`-1`) 찾은 곳으로 간다. 끝에서는 처음으로 돌아온다.
    fn find_step(&mut self, delta: isize) {
        let n = self.find_count() as isize;
        if n == 0 {
            return;
        }
        let next = match self.find.active {
            Some(a) => (a as isize + delta).rem_euclid(n),
            None if delta >= 0 => 0,
            None => n - 1,
        };
        self.find_activate(next as usize, true);
    }

    /// 지금 가리키는 곳 하나를 바꾸고 다음 곳으로 간다.
    fn find_replace_one(&mut self) {
        if !self.editing {
            return;
        }
        let Some(&(a, b)) = self.find.active.and_then(|i| self.find.matches.get(i)) else { return };
        if doc::char_slice(&self.buffer, a, b) == self.find.with {
            self.find_step(1);
            return;
        }
        let with = self.find.with.clone();
        let after = doc::replace_chars(&mut self.buffer, a, b, &with);
        self.cursor = Some((after, after));
        self.find.anchor = Some(after);
    }

    fn find_replace_all(&mut self) {
        if !self.editing {
            return;
        }
        let (text, n) = find::replace_all(&self.buffer, &self.find.query, &self.find.with, self.find.case);
        if n > 0 {
            self.buffer = text;
            self.cursor = None;
        }
        self.notice = Some((trf!("{n}곳을 바꿨습니다", "Replaced {n} occurrence(s)"), false));
    }

    /// 연 폴더의 모든 문서에서 찾아 결과 칸에 보여 준다. 편집 중인 문서는 저장 전 내용에서 찾는다.
    fn find_in_folder(&mut self) {
        if self.find.query.is_empty() {
            return;
        }
        self.search_folder(self.find.query.clone(), self.find.case);
        self.find.hits_open = true;
        self.find.hits_sel = 0;
        self.find.hits_scroll = true;
    }

    /// 열려 있는 결과 칸을 같은 검색어로 다시 찾는다. 선택해 둔 곳이 남아 있으면 그대로 가리킨다.
    fn refresh_hits(&mut self) {
        if !self.find.hits_open || self.find.hits_query.is_empty() {
            return;
        }
        let picked = self.find.hits.get(self.find.hits_sel).map(|h| (h.path.clone(), h.offset));
        self.search_folder(self.find.hits_query.clone(), self.find.hits_case);
        let f = &mut self.find;
        let same = picked.and_then(|(path, offset)| f.hits.iter().position(|h| h.path == path && h.offset == offset));
        f.hits_sel = same.unwrap_or(f.hits_sel.min(f.hits.len().saturating_sub(1)));
    }

    /// 폴더의 모든 문서에서 찾아 결과를 채운다.
    fn search_folder(&mut self, query: String, case: bool) {
        let mut hits = Vec::new();
        let mut rows = Vec::new();
        for f in &self.files {
            let text = if self.editing && self.current.as_ref() == Some(f) {
                self.buffer.clone()
            } else {
                match std::fs::read(self.root.join(f)) {
                    Ok(bytes) => doc::normalize_newlines(&String::from_utf8_lossy(&bytes)).0,
                    Err(_) => continue,
                }
            };
            let found = find::hits_in(f, &text, &query, case);
            if found.is_empty() {
                continue;
            }
            rows.push(HitRow::File(f.clone(), found.len()));
            rows.extend((hits.len()..hits.len() + found.len()).map(HitRow::Hit));
            hits.extend(found);
            if hits.len() >= MAX_HITS {
                break;
            }
        }
        let f = &mut self.find;
        f.hits_cut = hits.len() >= MAX_HITS;
        f.hits = hits;
        f.rows = rows;
        f.hits_query = query;
        f.hits_case = case;
    }

    /// 결과 칸의 한 곳을 연다: 그 문서로 가서 찾은 자리를 가리킨다.
    fn open_hit(&mut self, idx: usize) {
        let Some(hit) = self.find.hits.get(idx).cloned() else { return };
        self.find.hits_sel = idx;
        self.find.query = self.find.hits_query.clone();
        self.find.case = self.find.hits_case;
        self.find.open = true;
        self.find.jump = Some((hit.path.clone(), hit.offset, hit.line));
        self.find.stamp = 0;
        if self.current.as_deref() != Some(hit.path.as_str()) {
            self.request(Action::Navigate(hit.path));
        }
    }

    fn find_bar(&mut self, ui: &mut egui::Ui) {
        let count = self.find_count();
        let (mut step, mut run, mut close, mut one, mut all, mut toggle) = (0, false, false, false, false, false);
        egui::Panel::top("find").show(ui, |ui| {
            ui.add_space(2.0);
            let height = ui.spacing().interact_size.y;
            ui.horizontal(|ui| {
                ui.add_sized([52.0, height], egui::Label::new(tr("찾기", "Find")).selectable(false));
                let input = ui.add(
                    egui::TextEdit::singleline(&mut self.find.query)
                        .id(egui::Id::unique(FIND_ID))
                        .desired_width(220.0)
                        .lock_focus(true)
                        .hint_text(tr("찾을 내용", "Text to find")),
                );
                if std::mem::take(&mut self.find.focus) {
                    input.request_focus();
                    self.find.select_query = true;
                } else if self.find.select_query && input.has_focus() {
                    // 열 때마다 지난 검색어를 통째로 선택해 둔다. 바로 치면 덮어쓴다.
                    self.find.select_query = false;
                    let mut st = egui::text_edit::TextEditState::load(ui.ctx(), input.id).unwrap_or_default();
                    let end = egui::text::CCursor::new(self.find.query.chars().count());
                    st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)));
                    st.store(ui.ctx(), input.id);
                }
                if ui.button("↑").on_hover_text(tr("이전 (Shift+Enter, Shift+F3)", "Previous (Shift+Enter, Shift+F3)")).clicked() {
                    step = -1;
                }
                if ui.button("↓").on_hover_text(tr("다음 (Enter, F3)", "Next (Enter, F3)")).clicked() {
                    step = 1;
                }
                if !self.find.query.is_empty() && self.current.is_some() {
                    if count > 0 {
                        ui.label(format!("{}/{count}", self.find.active.map_or(0, |a| a + 1)));
                    } else if !self.find.folder {
                        ui.colored_label(egui::Color32::from_rgb(0xd0, 0x5a, 0x40), tr("찾는 내용이 없습니다", "No matches"));
                    }
                }
                ui.checkbox(&mut self.find.case, tr("대소문자 구분", "Match case"));
                ui.separator();
                ui.label(egui::RichText::new(tr("범위", "Scope")).weak());
                ui.selectable_value(&mut self.find.folder, false, tr("이 문서", "This document"));
                ui.selectable_value(&mut self.find.folder, true, tr("폴더 전체", "Whole folder")).on_hover_text(tr("연 폴더의 모든 문서에서 찾기 (Ctrl+Shift+F)", "Find in every document of the open folder (Ctrl+Shift+F)"));
                if self.find.folder && ui.button(tr("모두 찾기 (Enter)", "Find all (Enter)")).clicked() {
                    run = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("×").on_hover_text(tr("찾기 닫기 (Esc)", "Close find (Esc)")).clicked() {
                        close = true;
                    }
                    let hint = if self.editing { tr("바꾸기 줄 열기/닫기", "Show or hide the replace row") } else { tr("편집 모드로 넘어가 바꿉니다", "Switches to edit mode to replace") };
                    let can = self.current.is_some() && self.error.is_none();
                    let button = egui::Button::new(tr("바꾸기 (Ctrl+H)", "Replace (Ctrl+H)")).selected(self.find.replace && self.editing);
                    if ui.add_enabled(can, button).on_hover_text(hint).clicked() {
                        toggle = true;
                    }
                });
            });
            if self.find.replace && self.editing {
                ui.horizontal(|ui| {
                    ui.add_sized([52.0, height], egui::Label::new(tr("바꾸기", "Replace")).selectable(false));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.find.with)
                            .id(egui::Id::unique(REPLACE_ID))
                            .desired_width(220.0)
                            .lock_focus(true)
                            .hint_text(tr("바꿀 내용", "Replace with")),
                    );
                    let button = ui.add_enabled(count > 0, egui::Button::new(tr("바꾸기", "Replace"))).on_hover_text(tr("지금 가리키는 곳을 바꾸고 다음으로 (Enter)", "Replace this one and go to the next (Enter)"));
                    self.find.replace_rect = Some(button.rect);
                    if button.clicked() {
                        one = true;
                    }
                    if ui.add_enabled(count > 0, egui::Button::new(tr("모두 바꾸기", "Replace all"))).clicked() {
                        all = true;
                    }
                });
            }
            ui.add_space(2.0);
        });
        if let Some(id) = self.find.focus_next.take() {
            ui.ctx().memory_mut(|m| m.request_focus(id));
        }
        if step != 0 {
            self.find_step(step);
        }
        if run {
            self.find_in_folder();
        }
        if one {
            self.find_replace_one();
        }
        if all {
            self.find_replace_all();
        }
        if toggle {
            if self.editing {
                self.find.replace = !self.find.replace;
            } else {
                self.open_find(true);
            }
        }
        if close {
            self.close_find();
        }
    }

    /// 폴더 전체 찾기 결과 칸 (창 아래쪽)
    fn find_results(&mut self, ui: &mut egui::Ui) {
        let (mut open, mut close) = (None, false);
        let dark = ui.visuals().dark_mode;
        let panel = egui::Panel::bottom("find-results").resizable(true).default_size(200.0).min_size(90.0).show(ui, |ui| {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.strong(tr("찾기 결과", "Find results"));
                let docs = self.find.rows.iter().filter(|r| matches!(r, HitRow::File(..))).count();
                let (q, n) = (&self.find.hits_query, self.find.hits.len());
                let mut summary = trf!("\"{q}\" — 문서 {docs}개에서 {n}곳", "\"{q}\" — {n} match(es) in {docs} document(s)");
                if self.find.hits_cut {
                    summary += &trf!(" (처음 {}곳만 표시)", " (showing the first {})", MAX_HITS);
                }
                ui.label(egui::RichText::new(summary).weak());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("×").on_hover_text(tr("결과 닫기 (Esc)", "Close results (Esc)")).clicked() {
                        close = true;
                    }
                });
            });
            ui.separator();
            if self.find.hits.is_empty() {
                ui.label(egui::RichText::new(tr("찾는 내용이 없습니다", "No matches")).weak());
                return;
            }
            let row_h = ui.spacing().interact_size.y;
            let mut scroll = egui::ScrollArea::vertical().id_salt("find-results").auto_shrink([false, false]);
            if std::mem::take(&mut self.find.hits_scroll) {
                // 선택한 줄이 보이도록 옮긴다
                let at = self.find.rows.iter().position(|r| matches!(r, HitRow::Hit(i) if *i == self.find.hits_sel)).unwrap_or(0);
                let y = at as f32 * (row_h + ui.spacing().item_spacing.y);
                scroll = scroll.vertical_scroll_offset((y - ui.available_height() / 2.0).max(0.0));
            }
            let font = egui::TextStyle::Body.resolve(ui.style());
            let (plain, weak) = (ui.visuals().text_color(), ui.visuals().weak_text_color());
            let mark = find_colors(dark).0;
            scroll.show_rows(ui, row_h, self.find.rows.len(), |ui, range| {
                for row in &self.find.rows[range] {
                    match row {
                        HitRow::File(path, n) => {
                            ui.horizontal(|ui| {
                                ui.set_height(row_h);
                                ui.strong(path);
                                ui.label(egui::RichText::new(format!("({n})")).weak());
                            });
                        }
                        HitRow::Hit(i) => {
                            let hit = &self.find.hits[*i];
                            let (head, found, tail) = find::excerpt(hit, 40, 160);
                            let mut job = egui::text::LayoutJob::default();
                            job.append(&format!("{:>6}:  ", hit.line + 1), 0.0, egui::TextFormat::simple(font.clone(), weak));
                            job.append(&head, 0.0, egui::TextFormat::simple(font.clone(), plain));
                            job.append(&found, 0.0, egui::TextFormat { font_id: font.clone(), color: plain, background: mark, ..Default::default() });
                            job.append(&tail, 0.0, egui::TextFormat::simple(font.clone(), plain));
                            job.wrap.max_rows = 1;
                            job.wrap.break_anywhere = true;
                            let selected = *i == self.find.hits_sel;
                            if ui.add(egui::Button::selectable(selected, job).min_size(egui::vec2(ui.available_width(), row_h))).clicked() {
                                open = Some(*i);
                            }
                        }
                    }
                }
            });
        });
        self.find.hits_rect = Some(panel.response.rect);
        if let Some(i) = open {
            self.find.hits_focus = true;
            self.tree_focus = false;
            self.open_hit(i);
        }
        if close {
            self.find.hits_open = false;
            self.find.hits_focus = false;
        }
    }

    fn toggle_edit(&mut self) {
        if self.editing {
            self.request(Action::ExitEdit);
        } else {
            self.start_edit();
        }
    }

    /// 마크다운 링크 클릭은 egui가 '주소 열기' 명령으로 내보낸다. 프로젝트 안 링크는 여기서 가로챈다.
    fn intercept_links(&mut self, ctx: &egui::Context) {
        let Some(cur) = self.current.clone() else { return };
        let mut target = None;
        let mut web = None;
        ctx.output_mut(|o| {
            o.commands.retain(|c| match c {
                egui::OutputCommand::OpenUrl(u) => match doc::resolve_link(&cur, &u.url) {
                    Link::External => {
                        web = Some(u.url.clone());
                        false
                    }
                    Link::Doc(p) => {
                        target = Some(p);
                        false
                    }
                    Link::Anchor(_) | Link::Other(_) => false,
                },
                _ => true,
            })
        });
        if let Some(url) = web {
            self.open_web(&url);
        }
        if let Some(p) = target {
            if self.files.contains(&p) {
                self.request(Action::Navigate(p));
            } else {
                let name = p.rsplit('/').next().unwrap_or(&p).to_string();
                self.open_new_doc(doc::dir_of(&p), &name, Some(trf!("{}: {p}\n새로 만들까요?", "{}: {p}\nCreate it?", missing_label())));
            }
        }
    }

    /// 웹 주소(`http`, `https`, `mailto`)를 기본 브라우저나 메일 프로그램으로 연다. 그 밖의 주소는 열지 않는다.
    fn open_web(&mut self, url: &str) {
        if !doc::is_web_url(url) {
            self.notice = Some((trf!("열지 않는 종류의 주소입니다: {url}", "This kind of address is not opened: {url}"), true));
            return;
        }
        self.web_opened = Some(url.to_string());
        // 점검 중에는 브라우저를 띄우지 않는다
        #[cfg(debug_assertions)]
        if std::env::var_os("MDEDIT_SHOT").is_some() {
            return;
        }
        if !doc::open_web_url(url) {
            self.notice = Some((trf!("브라우저로 열지 못했습니다: {url}", "Could not open in the browser: {url}"), true));
        }
    }

    // ------------------------------------------------------------------
    // 화면

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("side").resizable(true).default_size(270.0).show(ui, |ui| {
            ui.add_space(6.0);
            ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text(tr("파일 이름 찾기", "Find by file name")).desired_width(f32::INFINITY));
            ui.separator();
            let current = self.current.clone().unwrap_or_default();
            if let Some(p) = self.expand.take() {
                self.open_ancestors(&p);
            }
            if self.reveal_current {
                self.open_ancestors(&current);
            }
            // 이름을 고치던 항목이나 선택한 항목이 밖에서 사라졌으면 그만둔다
            if self.name_form.as_ref().is_some_and(|f| !self.root.join(&f.target).exists()) {
                self.name_form = None;
            }
            if self.selected.as_ref().is_some_and(|(p, _)| !self.root.join(p).exists()) {
                self.selected = None;
            }
            let rows = self.rows();
            let selected = self.selected.clone();
            let rename = self.name_form.take();
            let mut view = TreeView {
                current: &current,
                selected: selected.as_ref().map(|(p, d)| (p.as_str(), *d)),
                focus: self.tree_focus,
                open: &self.open_dirs,
                all_open: !self.filter.trim().is_empty(),
                reveal: self.reveal_current,
                scroll_to_selected: self.scroll_to_selected,
                cmd: None,
                select: None,
                toggle: None,
                clicked: false,
                menu_open: false,
                rename,
                rename_done: None,
            };
            let area = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                show_rows(ui, &rows, &mut view);
                // 목록 아래 빈 곳을 우클릭하면 최상위 폴더에 대한 메뉴
                let rest = ui.allocate_response(egui::vec2(ui.available_width(), ui.available_height().max(40.0)), egui::Sense::click());
                view.clicked |= rest.clicked() || rest.secondary_clicked();
                let menu = rest.context_menu(|ui| {
                    if ui.button(tr("새 문서", "New document")).clicked() {
                        view.cmd = Some(TreeCmd::NewDoc(String::new()));
                        ui.close();
                    }
                    if ui.button(tr("새 폴더", "New folder")).clicked() {
                        view.cmd = Some(TreeCmd::NewFolder(String::new()));
                        ui.close();
                    }
                    if ui.button(tr("탐색기에서 열기", "Open in Explorer")).clicked() {
                        view.cmd = Some(TreeCmd::Reveal(String::new()));
                        ui.close();
                    }
                });
                view.menu_open |= menu.is_some();
            });
            let TreeView { cmd, select, toggle, clicked, menu_open, rename, rename_done, .. } = view;
            self.name_form = rename;
            self.reveal_current = false;
            self.scroll_to_selected = false;
            // 목록 안을 누르면 방향키가 목록으로 가고, 다른 곳을 누르면 목록을 떠난다
            let pressed_outside = ui.ctx().input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !area.inner_rect.contains(p)));
            if clicked {
                self.tree_focus = true;
            } else if pressed_outside && !menu_open && !self.modal_open() {
                self.tree_focus = false;
            }
            if let Some(d) = toggle {
                self.toggle_dir(&d);
            }
            if let Some(s) = select {
                self.selected = Some(s);
            }
            match rename_done {
                Some(true) => self.apply_name_form(),
                Some(false) => self.cancel_name_form(),
                None => {}
            }
            if let Some(c) = cmd {
                self.tree_command(c);
            }
        });
    }

    /// 확인 창처럼 다른 조작을 막는 창이 떠 있는지
    fn modal_open(&self) -> bool {
        self.confirm.is_some()
            || self.picker.is_some()
            || self.new_doc.is_some()
            || self.import.is_some()
            || self.image_form.is_some()
            || self.delete_form.is_some()
            || self.settings_open
    }

    // ------------------------------------------------------------------
    // 목록의 선택과 방향키

    /// 지금 목록에 보이는 줄
    fn rows(&self) -> Vec<doc::Row> {
        doc::visible_rows(&self.tree, &self.open_dirs, &self.filter.trim().to_lowercase())
    }

    /// 그 경로가 보이도록 상위 폴더를 모두 펼친다.
    fn open_ancestors(&mut self, path: &str) {
        let mut p = doc::dir_of(path);
        while !p.is_empty() {
            self.open_dirs.insert(p.to_string());
            p = doc::dir_of(p);
        }
    }

    /// 폴더를 접거나 펼친다. 접는 폴더 안에 선택이 있었으면 탐색기처럼 그 폴더로 선택을 옮긴다.
    fn toggle_dir(&mut self, path: &str) {
        if !self.open_dirs.remove(path) {
            self.open_dirs.insert(path.to_string());
        } else if self.selected.as_ref().is_some_and(|(s, _)| s != path && doc::moved_path(s, path, "").is_some()) {
            self.selected = Some((path.to_string(), true));
        }
    }

    fn tree_key(&mut self, key: doc::TreeKey) {
        let rows = self.rows();
        let sel = self.selected.as_ref().and_then(|(p, d)| rows.iter().position(|r| r.path == *p && r.is_dir == *d));
        match doc::tree_move(&rows, sel, &self.open_dirs, !self.filter.trim().is_empty(), key) {
            doc::TreeMove::Select(i) => {
                self.selected = Some((rows[i].path.clone(), rows[i].is_dir));
                self.scroll_to_selected = true;
            }
            doc::TreeMove::Open(p) => {
                self.open_dirs.insert(p);
            }
            doc::TreeMove::Close(p) => {
                self.open_dirs.remove(&p);
            }
            doc::TreeMove::Stay => {}
        }
    }

    /// Enter: 문서는 열고, 폴더는 접거나 펼친다.
    fn tree_enter(&mut self) {
        match self.selected.clone() {
            Some((p, true)) => self.toggle_dir(&p),
            Some((p, false)) if self.current.as_deref() != Some(p.as_str()) => self.request(Action::Navigate(p)),
            _ => {}
        }
    }

    // ------------------------------------------------------------------
    // 목록의 우클릭 동작

    fn tree_command(&mut self, cmd: TreeCmd) {
        match cmd {
            TreeCmd::Open(p) => self.request(Action::Navigate(p)),
            TreeCmd::NewDoc(folder) => self.open_new_doc(&folder, "", None),
            TreeCmd::NewFolder(parent) => self.create_folder(&parent),
            TreeCmd::Rename(path, is_dir) => self.start_rename(path, is_dir, false),
            TreeCmd::Delete(path, is_dir) => self.open_delete(path, is_dir),
            TreeCmd::Reveal(path) => self.reveal_in_explorer(&path),
        }
    }

    /// 지금 열린 문서가 `path`이거나 그 폴더 안에 있는지
    fn touches_current(&self, path: &str) -> bool {
        self.current.as_deref().is_some_and(|c| doc::moved_path(c, path, "").is_some())
    }

    fn open_delete(&mut self, path: String, is_dir: bool) {
        let full = self.root.join(&path);
        self.delete_form = Some(DeleteForm {
            file_count: if is_dir { doc::count_files(&full) } else { 1 },
            linked: doc::linked_from(&self.root, &self.files, &path),
            unsaved: self.is_dirty() && self.touches_current(&path),
            path,
            is_dir,
            error: None,
        });
    }

    /// 확인 창에서 고른 대로 휴지통으로 보낸다. 열려 있던 문서가 사라지면 다른 문서로 넘어간다.
    fn confirm_delete(&mut self) {
        // 지운 자리의 이웃으로 선택을 옮기려고 지우기 전 위치를 적어 둔다
        let row_idx = self.delete_form.as_ref().and_then(|f| self.rows().iter().position(|r| r.path == f.path));
        let Some(form) = self.delete_form.as_mut() else { return };
        let path = form.path.clone();
        let full = self.root.join(&path);
        // 프로젝트 폴더 자체나 그 밖의 것은 지우지 않는다
        let inside = doc::path_in_root(&self.root, &full).is_some_and(|rel| !rel.is_empty());
        let result = if inside { doc::trash(&full) } else { Err(tr("프로젝트 폴더 안의 파일만 지울 수 있습니다.", "Only files inside the project folder can be deleted.").to_string()) };
        if let Err(e) = result {
            form.error = Some(e);
            return;
        }
        self.delete_form = None;
        let was_current = self.touches_current(&path);
        let sel_gone = self.selected.as_ref().is_some_and(|(s, _)| doc::moved_path(s, &path, "").is_some());
        self.history.retain(|h| doc::moved_path(h, &path, "").is_none());
        self.rescan();
        self.rendered_hash = 0;
        if was_current {
            self.editing = false;
            self.conflict = false;
            self.buffer.clear();
            self.current = None;
            self.hist_idx = self.history.len().saturating_sub(1);
            let next = self.files.iter().find(|f| *f == "wiki/index.md").or_else(|| self.files.first()).cloned();
            match next {
                Some(f) => self.navigate(f),
                None => {
                    self.segments.clear();
                    self.frontmatter.clear();
                    self.source.clear();
                    self.error = Some(tr("md 파일이 없습니다.", "No md files here.").into());
                }
            }
        } else {
            self.hist_idx = self.history.iter().rposition(|h| Some(h) == self.current.as_ref()).unwrap_or(self.history.len().saturating_sub(1));
            if !self.editing {
                self.render_source();
            }
        }
        if sel_gone {
            let rows = self.rows();
            self.selected = row_idx.and_then(|i| rows.get(i.min(rows.len().saturating_sub(1)))).map(|r| (r.path.clone(), r.is_dir));
            self.scroll_to_selected = true;
        }
        self.notice = Some((trf!("휴지통으로 보냈습니다: {path}", "Moved to Recycle Bin: {path}"), false));
    }

    /// 목록의 그 항목을 제자리 입력 칸으로 바꾼다.
    fn start_rename(&mut self, path: String, is_dir: bool, created: bool) {
        // 찾기에 걸러져 안 보이는 항목은 고칠 수 없으므로 찾기를 푼다
        self.filter.clear();
        self.expand = Some(path.clone());
        self.selected = Some((path.clone(), is_dir));
        self.tree_focus = true;
        let name = path.rsplit('/').next().unwrap_or(&path).to_string();
        self.name_form = Some(NameForm { target: path, is_dir, name, error: None, focus: true, created });
    }

    /// 탐색기처럼 '새 폴더'를 바로 만들고 이름을 고치게 한다.
    fn create_folder(&mut self, parent: &str) {
        let dir = if parent.is_empty() { self.root.clone() } else { self.root.join(parent) };
        let path = doc::unique_path(&dir, tr("새 폴더", "New folder"));
        if let Err(e) = std::fs::create_dir(&path) {
            self.notice = Some((trf!("폴더를 만들 수 없습니다: {e}", "Cannot create folder: {e}"), true));
            return;
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.rescan();
        self.start_rename(if parent.is_empty() { name } else { format!("{parent}/{name}") }, true, true);
    }

    /// 이름 입력을 그만둔다. 방금 만든 폴더는 '새 폴더'라는 이름으로 남는다.
    fn cancel_name_form(&mut self) {
        if let Some(form) = self.name_form.take() {
            if form.created {
                self.notice = Some((trf!("폴더를 만들었습니다: {}/", "Created folder: {}/", form.target), false));
            }
        }
    }

    /// 입력한 이름으로 바꾼다. 쓸 수 없는 이름이면 입력 칸을 닫지 않고 이유를 보여 준다.
    fn apply_name_form(&mut self) {
        let Some(form) = self.name_form.as_mut() else { return };
        let old = form.target.clone();
        let (is_dir, created) = (form.is_dir, form.created);
        let old_name = old.rsplit('/').next().unwrap_or(&old).to_string();
        // 이름이 바뀌면 끊길 링크 수 (바꾸기 전에 세어 둔다)
        let linked = if created { 0 } else { doc::linked_from(&self.root, &self.files, &old).len() };
        let result = (|| -> Result<String, String> {
            let name = if is_dir { doc::validate_folder_name(&form.name)? } else { doc::validate_name(&form.name)? };
            let parent = doc::dir_of(&old);
            let new = if parent.is_empty() { name.clone() } else { format!("{parent}/{name}") };
            if name == old_name {
                return Ok(new);
            }
            // 대소문자만 바꾸는 경우는 같은 파일이므로 허용한다
            if self.root.join(&new).exists() && name.to_lowercase() != old_name.to_lowercase() {
                return Err(tr("이미 있는 이름입니다.", "That name is already taken.").into());
            }
            std::fs::rename(self.root.join(&old), self.root.join(&new)).map_err(|e| trf!("이름을 바꿀 수 없습니다: {e}", "Cannot rename: {e}"))?;
            Ok(new)
        })();
        let new = match result {
            Ok(n) => n,
            Err(e) => {
                form.error = Some(e);
                form.focus = true;
                return;
            }
        };
        self.name_form = None;
        if created {
            self.notice = Some((trf!("폴더를 만들었습니다: {new}/", "Created folder: {new}/"), false));
        }
        if new != old {
            // 열려 있는 문서와 방문 기록이 옛 경로를 가리키면 새 경로로 옮긴다
            let moved = |p: &mut String| {
                if let Some(n) = doc::moved_path(p, &old, &new) {
                    *p = n;
                }
            };
            self.history.iter_mut().for_each(moved);
            if let Some(c) = self.current.as_mut() {
                moved(c);
            }
            if let Some(c) = self.edit_after_nav.as_mut() {
                moved(c);
            }
            self.open_dirs = self.open_dirs.drain().map(|p| doc::moved_path(&p, &old, &new).unwrap_or(p)).collect();
            self.reveal_current = true;
            if !created {
                let mut msg = trf!("이름을 바꿨습니다: {old} → {new}", "Renamed: {old} → {new}");
                if linked > 0 {
                    msg += &trf!(" · 이것을 링크한 문서 {linked}개의 링크가 끊겼습니다", " · links from {linked} document(s) are now broken");
                }
                self.notice = Some((msg, false));
            }
        }
        self.rescan();
        self.rendered_hash = 0;
        if !self.editing {
            self.render_source();
        }
        self.selected = Some((new.clone(), is_dir));
        self.scroll_to_selected = true;
        self.expand = Some(new);
    }

    /// Windows 탐색기에서 그 파일(폴더)을 선택한 상태로 보여 준다. 최상위면 프로젝트 폴더를 연다.
    fn reveal_in_explorer(&mut self, path: &str) {
        let full = if path.is_empty() { self.root.clone() } else { self.root.join(path) };
        let win = doc::plain_path(&full).trim_end_matches('/').replace('/', "\\");
        let mut cmd = std::process::Command::new("explorer.exe");
        #[cfg(windows)]
        {
            // 탐색기는 `/select,"경로"` 꼴만 알아듣는다. 표준 인자 따옴표 처리로는 이 꼴이 나오지 않는다.
            use std::os::windows::process::CommandExt;
            cmd.raw_arg(if path.is_empty() { format!("\"{win}\"") } else { format!("/select,\"{win}\"") });
        }
        if let Err(e) = cmd.spawn() {
            self.notice = Some((trf!("탐색기를 열 수 없습니다: {e}", "Cannot open Explorer: {e}"), true));
        }
    }

    /// 타이틀바 바로 아래의 메뉴 줄
    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button(tr("파일", "File"), |ui| {
                    if ui.add_enabled(!self.closed, egui::Button::new(tr("새 문서 (Ctrl+N)", "New document (Ctrl+N)"))).clicked() {
                        let folder = doc::dir_of(self.current.as_deref().unwrap_or("")).to_string();
                        self.open_new_doc(&folder, "", None);
                        ui.close();
                    }
                    if ui.button(tr("파일 열기 (Ctrl+O)", "Open file (Ctrl+O)")).clicked() {
                        ui.close();
                        self.pick_open_file();
                    }
                    if ui.button(tr("폴더 열기", "Open folder")).clicked() {
                        ui.close();
                        self.pick_open_folder();
                    }
                    if ui.add_enabled(!self.closed, egui::Button::new(tr("폴더 닫기", "Close folder"))).clicked() {
                        ui.close();
                        self.request(Action::CloseFolder);
                    }
                    if ui.add_enabled(!self.closed, egui::Button::new(tr("새로고침 (F5)", "Refresh (F5)"))).clicked() {
                        ui.close();
                        self.refresh(ui.ctx());
                        self.focus_editor = self.editing;
                    }
                    ui.separator();
                    if ui.add_enabled(!self.closed, egui::Button::new(tr("가져오기 (프로젝트로 복사)", "Import (copy into project)"))).clicked() {
                        ui.close();
                        self.pick_import();
                    }
                    if ui.add_enabled(self.editing, egui::Button::new(tr("이미지 넣기", "Insert image"))).on_disabled_hover_text(tr("편집 모드에서 쓸 수 있습니다", "Available in edit mode")).clicked() {
                        ui.close();
                        self.pick_images();
                    }
                    ui.separator();
                    if ui.button(tr("종료 (Alt+F4)", "Exit (Alt+F4)")).clicked() {
                        ui.close();
                        self.request_exit(ui.ctx());
                    }
                });
                // 설정은 메뉴 안에 숨기지 않고 바로 보이게 둔다. 누르면 설정 창이 뜬다.
                if ui.button(tr("설정", "Settings")).clicked() {
                    self.image_folder_draft = self.image_folder.clone();
                    self.settings_open = true;
                }
            });
        });
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                let can_back = self.hist_idx > 0;
                let can_fwd = self.hist_idx + 1 < self.history.len();
                if ui.add_enabled(can_back, egui::Button::new("←")).on_hover_text(tr("뒤로 (Alt+←)", "Back (Alt+←)")).clicked() {
                    self.request(Action::History(-1));
                }
                if ui.add_enabled(can_fwd, egui::Button::new("→")).on_hover_text(tr("앞으로 (Alt+→)", "Forward (Alt+→)")).clicked() {
                    self.request(Action::History(1));
                }
                let tip = tr("새로고침 (F5): 문서, 폴더 목록, 이미지를 새로 읽습니다", "Refresh (F5): reads the document, folder list and images again");
                if refresh_button(ui, !self.closed).on_hover_text(tip).clicked() {
                    self.refresh(ui.ctx());
                    // 편집하던 자리에서 계속 칠 수 있게 한다
                    self.focus_editor = self.editing;
                }
                if self.is_dirty() {
                    ui.label(egui::RichText::new("●").weak()).on_hover_text(tr("저장하지 않은 변경이 있습니다", "Unsaved changes"));
                }
                // 상대 경로와 전체 경로를 함께 보여 준다. 클릭하면 그 경로를 복사한다.
                if let Some(cur) = self.current.clone() {
                    let full = doc::plain_path(&self.root.join(&cur)).replace('/', "\\");
                    // 오른쪽 버튼에 가려지지 않게, 자리가 모자라면 앞쪽을 줄인다
                    let pad = 2.0 * ui.spacing().item_spacing.x;
                    let room = ui.available_width() - self.top_right_w - pad;
                    let shown = elide_front(ui, &cur, room).unwrap_or_else(|| format!("…/{}", doc::file_stem(&cur)));
                    let rel = ui
                        .add(egui::Label::new(shown).selectable(false).sense(egui::Sense::click()))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(trf!("{cur}\n{full}\n(클릭하면 상대 경로 복사)", "{cur}\n{full}\n(click to copy the relative path)"));
                    if rel.clicked() {
                        ui.ctx().copy_text(cur.clone());
                        self.notice = Some((tr("상대 경로를 복사했습니다", "Copied the relative path").into(), false));
                    }
                    let room = ui.available_width() - self.top_right_w - pad;
                    if let Some(shown) = elide_front(ui, &full, room) {
                        let abs = ui
                            .add(egui::Label::new(egui::RichText::new(shown).weak()).selectable(false).sense(egui::Sense::click()))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(trf!("{full}\n(클릭하면 복사)", "{full}\n(click to copy)"));
                        if abs.clicked() {
                            ui.ctx().copy_text(full);
                            self.notice = Some((tr("전체 경로를 복사했습니다", "Copied the full path").into(), false));
                        }
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(if self.dark { tr("밝게", "Light") } else { tr("어둡게", "Dark") }).on_hover_text(tr("밝게/어둡게 바꾸기", "Switch between light and dark")).clicked() {
                        self.dark = !self.dark;
                        ui.ctx().set_theme(if self.dark { egui::Theme::Dark } else { egui::Theme::Light });
                    }
                    let can_edit = self.current.is_some() && self.error.is_none();
                    let label = if self.editing { tr("보기로 (Ctrl+E)", "View (Ctrl+E)") } else { tr("편집 (Ctrl+E)", "Edit (Ctrl+E)") };
                    if ui.add_enabled(can_edit, egui::Button::new(label)).clicked() {
                        self.toggle_edit();
                    }
                    if self.editing && ui.add_enabled(self.is_dirty(), egui::Button::new(tr("저장 (Ctrl+S)", "Save (Ctrl+S)"))).clicked() {
                        self.save(false);
                    }
                    // 찾기는 늘 보이는 자리에 둔다. 한 번 더 누르면 닫힌다.
                    if ui.add(egui::Button::new(tr("찾기 (Ctrl+F)", "Find (Ctrl+F)")).selected(self.find.open)).clicked() {
                        if self.find.open {
                            self.close_find();
                        } else {
                            self.open_find(false);
                        }
                    }
                    if let Some(left) = self.refreshed.and_then(|t| REFRESH_NOTE.checked_sub(t.elapsed())) {
                        ui.label(egui::RichText::new(tr("새로고침했습니다", "Refreshed")).weak());
                        ui.ctx().request_repaint_after(left);
                    } else if let Some((n, is_error)) = &self.notice {
                        if *is_error {
                            ui.colored_label(egui::Color32::from_rgb(0xd0, 0x5a, 0x40), n);
                        } else {
                            ui.label(egui::RichText::new(n).weak());
                        }
                    }
                    self.top_right_w = ui.min_rect().width();
                });
            });
        });
    }

    /// 연 폴더가 없을 때의 화면: 끌어다 놓거나 눌러서 열라고 안내한다.
    fn welcome(&mut self, ui: &mut egui::Ui) {
        let (mut pick_folder, mut pick_file) = (false, false);
        egui::CentralPanel::default().show(ui, |ui| {
            let avail = ui.available_rect_before_wrap();
            let size = egui::vec2((avail.width() - 40.0).clamp(200.0, 480.0), 230.0);
            let rect = egui::Rect::from_center_size(avail.center(), size);
            let zone = ui.interact(rect, ui.scope_id().with("welcome-drop"), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            // 파일을 끌고 창 위에 올라와 있을 때도 상자를 밝힌다
            let lit = zone.hovered() || ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
            let visuals = ui.visuals().clone();
            if lit {
                ui.painter().rect_filled(rect, 10.0, visuals.faint_bg_color);
            }
            let stroke = egui::Stroke::new(1.5, if lit { visuals.selection.stroke.color } else { visuals.weak_text_color() });
            let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()];
            ui.painter().extend(egui::Shape::dashed_line(&corners, stroke, 8.0, 6.0));
            pick_folder = zone.clicked();

            ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(16.0)), |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(30.0);
                    let title = tr("폴더나 .md 파일을 여기에 끌어다 놓으세요", "Drop a folder or an .md file here");
                    ui.add(egui::Label::new(egui::RichText::new(title).size(18.0).strong()).selectable(false));
                    ui.add_space(6.0);
                    let hint = tr("또는 이 상자를 눌러 폴더를 엽니다", "or click this box to open a folder");
                    ui.add(egui::Label::new(egui::RichText::new(hint).weak()).selectable(false));
                    ui.add_space(20.0);
                    pick_folder |= ui.button(tr("폴더 열기", "Open folder")).clicked();
                    ui.add_space(4.0);
                    pick_file = ui.button(tr("파일 열기 (Ctrl+O)", "Open file (Ctrl+O)")).clicked();
                });
            });
            if let Some((n, is_error)) = &self.notice {
                let color = if *is_error { visuals.error_fg_color } else { visuals.weak_text_color() };
                let font = egui::TextStyle::Body.resolve(ui.style());
                ui.painter().text(egui::pos2(rect.center().x, rect.bottom() + 20.0), egui::Align2::CENTER_CENTER, n, font, color);
            }
        });
        if pick_file {
            self.pick_open_file();
        } else if pick_folder {
            self.pick_open_folder();
        }
    }

    fn content(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            if self.editing {
                self.edit_view(ui);
                return;
            }
            let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
            if self.scroll_to_top {
                scroll = scroll.vertical_scroll_offset(0.0);
                self.scroll_to_top = false;
            }
            scroll.show(ui, |ui| {
                let margin = ((ui.available_width() - MAX_DOC_WIDTH) / 2.0).max(12.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(margin);
                    ui.vertical(|ui| {
                        ui.set_max_width(MAX_DOC_WIDTH.min(ui.available_width() - 12.0));
                        ui.add_space(12.0);
                        self.doc_body(ui);
                        ui.add_space(60.0);
                    });
                });
            });
        });
    }

    /// 편집 화면: 왼쪽 원문, 오른쪽 미리보기
    fn edit_view(&mut self, ui: &mut egui::Ui) {
        if self.conflict {
            ui.horizontal(|ui| {
                ui.colored_label(egui::Color32::from_rgb(0xd0, 0x5a, 0x40), tr("이 문서가 밖에서 바뀌었습니다.", "This document was changed outside the viewer."));
                if ui.button(tr("다시 불러오기 (내 변경 버림)", "Reload (discard my changes)")).clicked() {
                    self.conflict = false;
                    self.load_current();
                }
                if ui.button(tr("내 것으로 덮어쓰기", "Overwrite with mine")).clicked() {
                    self.save(true);
                }
            });
            ui.separator();
        }
        let buffer = std::mem::take(&mut self.buffer);
        self.render_text(&buffer);
        self.buffer = buffer;

        // 왼쪽 편집 | 경계선 | 오른쪽 미리보기. 경계선을 끌어 비율을 바꾼다.
        let area = ui.available_rect_before_wrap();
        let total = (area.width() - SPLIT_HANDLE).max(1.0);
        self.split = doc::clamp_split(self.split, total, MIN_PANE);
        let left_w = (total * self.split).round();
        let handle = egui::Rect::from_min_size(egui::pos2(area.min.x + left_w, area.min.y), egui::vec2(SPLIT_HANDLE, area.height()));
        let left = egui::Rect::from_min_max(area.min, egui::pos2(handle.min.x, area.max.y));
        let right = egui::Rect::from_min_max(egui::pos2(handle.max.x, area.min.y), area.max);

        let resp = ui
            .interact(handle, ui.scope_id().with("split-handle"), egui::Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        if resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            if let Some(p) = resp.interact_pointer_pos() {
                self.split = doc::clamp_split((p.x - area.min.x - SPLIT_HANDLE / 2.0) / total, total, MIN_PANE);
            }
        }
        if resp.double_clicked() {
            self.split = 0.5;
        }
        let stroke = if resp.dragged() || resp.hovered() {
            egui::Stroke::new(2.0, ui.visuals().selection.bg_fill)
        } else {
            ui.visuals().widgets.noninteractive.bg_stroke
        };
        ui.painter().vline(handle.center().x, handle.y_range(), stroke);

        let layout = egui::Layout::top_down(egui::Align::LEFT);
        let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left).layout(layout));
        left_ui.set_clip_rect(left);
        self.editor(&mut left_ui);

        let mut right_ui = ui.new_child(egui::UiBuilder::new().max_rect(right).layout(layout));
        right_ui.set_clip_rect(right);
        let mut preview = egui::ScrollArea::vertical().id_salt("preview").auto_shrink([false, false]);
        if std::mem::take(&mut self.preview_to_top) {
            preview = preview.vertical_scroll_offset(0.0);
        }
        let preview = preview.show(&mut right_ui, |ui| {
            ui.add_space(4.0);
            self.doc_body(ui);
            ui.add_space(60.0);
        });
        self.pane_scroll[1] = preview.state.clamped_offset().y;
        self.follow_badge(ui, right);
        ui.allocate_rect(area, egui::Sense::hover());
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        let id = egui::Id::unique(EDITOR_ID);
        let ctx = ui.ctx().clone();
        if let Some(c) = self.set_cursor.take() {
            if let Some(mut st) = egui::text_edit::TextEditState::load(&ctx, id) {
                let cc = egui::text::CCursor::new(c);
                st.cursor.set_char_range(Some(egui::text::CCursorRange::one(cc)));
                st.store(&ctx, id);
            }
            ctx.memory_mut(|m| m.request_focus(id));
        }
        if let Some((a, b)) = self.find.select.take() {
            // 찾은 곳을 선택해 둔다. 포커스는 건드리지 않는다 (찾기 입력 칸에 있을 수 있다).
            let mut st = egui::text_edit::TextEditState::load(&ctx, id).unwrap_or_default();
            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(a), egui::text::CCursor::new(b))));
            st.store(&ctx, id);
            self.cursor = Some((b, a));
        }
        if self.focus_editor {
            self.focus_editor = false;
            ctx.memory_mut(|m| m.request_focus(id));
        }
        let mut scroll = egui::ScrollArea::vertical().id_salt("editor").auto_shrink([false, false]);
        if std::mem::take(&mut self.editor_to_top) {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        let area = scroll.show(ui, |ui| {
            let out = egui::TextEdit::multiline(&mut self.buffer)
                .id(id)
                .desired_width(f32::INFINITY)
                .min_size(egui::vec2(0.0, ui.available_height()))
                .lock_focus(true)
                .show(ui);
            if let Some(r) = out.cursor_range {
                self.cursor = Some((r.primary.index.into(), r.secondary.index.into()));
            }
            // 커서 줄이 바뀌면 미리보기를 그 줄에 맞춘다
            if let (Some(_), Some((p, _))) = (out.cursor_range, self.cursor) {
                let line = self.buffer.chars().take(p).filter(|&c| c == '\n').count();
                if self.follow_line.is_some_and(|l| l != line) {
                    self.follow_pending = true;
                }
                self.follow_line = Some(line);
            }
            // 보기 화면에서 들어왔으면 보던 줄을 맨 위에 맞춘다. 평소에는 맨 위에 보이는 줄을 적어 둔다.
            let origin = out.galley_pos.to_vec2();
            let view = ui.clip_rect();
            if let Some(line) = self.sync_editor.take().filter(|_| !self.find.reveal) {
                let at = self.buffer[..doc::line_start(&self.buffer, line)].chars().count();
                let row = out.galley.pos_from_cursor(egui::text::CCursor::new(at)).translate(origin);
                // 첫 줄이면 위 여백까지 다 보이게 맨 위로
                let target = if line == 0 { row.translate(egui::vec2(0.0, -40.0)) } else { row };
                ui.scroll_to_rect_animation(target, Some(egui::Align::TOP), egui::style::ScrollAnimation::none());
                // 커서가 맞춘 화면 밖에 있으면 맨 윗줄로 옮긴다 (그대로 두면 글자를 치는 순간 예전 자리로 화면이 튄다)
                let seen = self.cursor.filter(|_| out.cursor_range.is_some()).is_some_and(|(p, _)| {
                    let y = out.galley.pos_from_cursor(egui::text::CCursor::new(p)).translate(origin).top();
                    y >= row.top() && y + row.height() <= row.top() + view.height()
                });
                if !seen {
                    self.set_cursor = Some(at);
                    self.cursor = Some((at, at));
                    self.follow_line = Some(line);
                }
                self.edit_line = Some(line);
                ui.ctx().request_repaint();
            } else {
                let top = out.galley.cursor_from_pos(egui::vec2(0.0, (view.top() + SYNC_PROBE - out.galley_pos.y).max(0.0)));
                self.edit_line = Some(self.buffer.chars().take(usize::from(top.index)).filter(|&c| c == '\n').count());
            }
            // Ctrl+Enter 줄바꿈은 편집 영역이 이번 입력을 반영한 뒤의 커서에 넣는다.
            // 한글을 조합하는 중에 누르면 글자 확정과 키가 함께 들어와, 키를 받은 자리에서 넣으면 마지막 글자 앞에 들어간다.
            if self.pending_break && !self.composing {
                self.pending_break = false;
                let (a, b) = self.cursor.unwrap_or_else(|| {
                    let n = self.buffer.chars().count();
                    (n, n)
                });
                self.set_cursor = Some(doc::insert_hard_break(&mut self.buffer, a, b));
                ui.ctx().request_repaint();
            }
            if self.pending_link && !self.composing {
                self.pending_link = false;
                let (a, b) = self.cursor.unwrap_or_else(|| {
                    let n = self.buffer.chars().count();
                    (n, n)
                });
                self.open_picker((a.min(b), a.max(b)), true);
            }
            // 찾은 곳을 글 위에 반투명하게 칠한다. 화면에 보이는 줄만 칠한다.
            if self.find.open && !self.find.matches.is_empty() {
                let (mark, current) = find_overlay_colors();
                let origin = out.galley_pos.to_vec2();
                let clip = ui.clip_rect();
                let (left, right) = (out.galley_pos.x, out.response.response.rect.right());
                let place = |c: usize| out.galley.pos_from_cursor(egui::text::CCursor::new(c)).translate(origin);
                for (k, &(a, b)) in self.find.matches.iter().enumerate() {
                    let (ra, rb) = (place(a), place(b));
                    if rb.bottom() < clip.top() {
                        continue;
                    }
                    if ra.top() > clip.bottom() {
                        break;
                    }
                    let color = if Some(k) == self.find.active { current } else { mark };
                    if (ra.top() - rb.top()).abs() < 1.0 {
                        ui.painter().rect_filled(egui::Rect::from_min_max(ra.left_top(), rb.right_bottom()), 2.0, color);
                    } else {
                        // 줄이 넘어간 곳: 앞줄 끝까지와 뒷줄 처음부터
                        ui.painter().rect_filled(egui::Rect::from_min_max(ra.left_top(), egui::pos2(right, ra.bottom())), 2.0, color);
                        ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(left, rb.top()), rb.right_bottom()), 2.0, color);
                    }
                }
                if std::mem::take(&mut self.find.reveal) {
                    if let Some(&(a, _)) = self.find.active.and_then(|i| self.find.matches.get(i)) {
                        ui.scroll_to_rect(place(a).expand2(egui::vec2(0.0, 60.0)), None);
                    }
                }
            }
            if out.response.response.changed() {
                if let Some((p, s)) = self.cursor {
                    if p == s {
                        if let Some(start) = doc::wiki_trigger(&self.buffer, p) {
                            self.open_picker((start, p), false);
                        }
                    }
                }
            }
        });
        self.pane_scroll[0] = area.state.clamped_offset().y;
    }

    fn doc_body(&mut self, ui: &mut egui::Ui) {
        if let Some(e) = &self.error {
            ui.label(egui::RichText::new(e).weak());
            return;
        }
        // 강조 범위는 그리는 글과 반드시 같은 글에서 구한 것이어야 한다 (어긋나면 글자 중간을 가리킬 수 있다).
        // 이번 프레임에 글이 바뀌었으면 그리기 직전에 다시 맞춘다.
        self.find_sync();
        let content_top = ui.cursor().top();
        let dark = ui.visuals().dark_mode;
        if !self.frontmatter.is_empty() {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::Grid::new("frontmatter").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
                    for (k, vs) in &self.frontmatter {
                        ui.label(egui::RichText::new(k).weak());
                        ui.label(vs.join("\n"));
                        ui.end_row();
                    }
                });
            });
            ui.add_space(8.0);
        }
        if !self.broken.is_empty() {
            ui.label(
                egui::RichText::new(trf!(
                    "아직 없는 문서 {}개 (삭제됐거나 아직 작성되지 않음): {}", "{} link(s) to documents not created yet (deleted or not written): {}",
                    self.broken.len(),
                    self.broken.join(", ")
                ))
                .weak(),
            );
            ui.add_space(6.0);
        }
        let base = self.root.join(doc::dir_of(self.current.as_deref().unwrap_or("")));
        let scheme = format!("{}/", doc::file_uri(&base));
        let (pending_bg, pending_line) = if dark {
            (egui::Color32::from_rgb(0x3a, 0x31, 0x20), egui::Color32::from_rgb(0xc4, 0x8a, 0x1c))
        } else {
            (egui::Color32::from_rgb(0xff, 0xf6, 0xe0), egui::Color32::from_rgb(0xe0, 0xa5, 0x26))
        };
        let segments = std::mem::take(&mut self.segments);
        // 조각마다 [조각 위, 마크다운을 그리기 시작한 곳, 조각 아래]의 화면 세로 위치 (커서 줄 따라가기에 쓴다)
        let mut spans: Vec<[f32; 3]> = Vec::with_capacity(segments.len());
        for (i, seg) in segments.iter().enumerate() {
            let top = ui.cursor().top();
            let viewer_top = match seg {
                Segment::Image(img) => {
                    ui.push_id(i, |ui| self.image_block(ui, img));
                    top
                }
                Segment::Normal(md) => {
                    ui.push_id(i, |ui| {
                        let t = ui.cursor().top();
                        md_viewer(&scheme, dark).show_with_id(segment_id(i), ui, &mut self.cache, md);
                        t
                    })
                    .inner
                }
                Segment::Table(md, indent) => {
                    ui.push_id(i, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.add_space(LIST_INDENT * (indent / 2).clamp(1, 4) as f32);
                            ui.vertical(|ui| {
                                let t = ui.cursor().top();
                                md_viewer(&scheme, dark).show_with_id(segment_id(i), ui, &mut self.cache, md);
                                t
                            })
                            .inner
                        })
                        .inner
                    })
                    .inner
                }
                Segment::Pending(md) => {
                    ui.add_space(4.0);
                    let t = ui
                        .push_id(i, |ui| {
                            egui::Frame::new()
                                .fill(pending_bg)
                                .stroke(egui::Stroke::new(1.0, pending_line))
                                .corner_radius(6)
                                .inner_margin(egui::Margin::symmetric(12, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    let t = ui.cursor().top();
                                    md_viewer(&scheme, dark).show_with_id(segment_id(i), ui, &mut self.cache, md);
                                    t
                                })
                                .inner
                        })
                        .inner;
                    ui.add_space(4.0);
                    t
                }
            };
            spans.push([top, viewer_top, ui.cursor().top()]);
        }
        self.segments = segments;
        self.follow_preview(ui, content_top, &spans);
        self.sync_body_view(ui, content_top, &spans);
        if let Some((line, width)) = self.resized.take() {
            self.apply_resize(line, width);
        }
    }

    /// 편집 칸의 커서 줄에 해당하는 곳이 미리보기에 보이게 한다 (설정 `follow_cursor`).
    /// 이미 보이면 그대로 두고, 화면 밖이면 가운데쯤 오게 옮긴다. 커서 줄이 바뀐 프레임에만 옮긴다.
    fn follow_preview(&mut self, ui: &egui::Ui, content_top: f32, spans: &[[f32; 3]]) {
        self.follow_view = None;
        let pending = std::mem::take(&mut self.follow_pending);
        if !self.editing || !self.follow_cursor {
            return;
        }
        let Some(line) = self.follow_line else { return };
        let (y0, y1) = self.cursor_span(line, content_top, spans);
        let clip = ui.clip_rect();
        self.follow_view = Some([y0 - content_top, y1 - content_top, clip.top() - content_top, clip.bottom() - content_top]);
        if pending && (y0 < clip.top() || y1 > clip.bottom()) {
            let target = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), y0..=y1);
            ui.scroll_to_rect(target, Some(egui::Align::Center));
            self.follow_flash = Some(Instant::now());
        }
    }

    /// 문서의 `line`번째 줄이 미리보기에서 차지하는 화면 세로 범위 (블록 단위로 어림한다).
    /// 미리보기 라이브러리가 문단·제목·코드 블록마다 적어 둔 (원문 위치, 화면 위치)를 기준점으로 삼고,
    /// 그 사이(목록·표·인용)는 곧게 이어 어림한다.
    fn cursor_span(&mut self, line: usize, content_top: f32, spans: &[[f32; 3]]) -> (f32, f32) {
        let top_of_doc = (content_top, content_top + FOLLOW_LINE);
        // 머리말 안이면 맨 위
        let Some(body_line) = line.checked_sub(self.body_line0) else { return top_of_doc };
        let Some(i) = self.seg_lines.partition_point(|&l| l <= body_line).checked_sub(1) else { return top_of_doc };
        let Some(&[top, viewer_top, bottom]) = spans.get(i) else { return top_of_doc };
        let (offset, len) = match self.segments.get(i) {
            Some(Segment::Normal(md) | Segment::Pending(md) | Segment::Table(md, _)) => (doc::line_start(md, body_line - self.seg_lines[i]), md.len()),
            // 이미지는 위쪽이 보이면 된다
            Some(Segment::Image(_)) | None => return (top, bottom.min(top + 4.0 * FOLLOW_LINE)),
        };
        let anchors = self.anchors(i, viewer_top, bottom, len);
        let y = doc::interpolate_y(&anchors, offset).clamp(top, bottom.max(top));
        (y, (y + FOLLOW_LINE).min(bottom.max(y)))
    }

    /// 조각 `i`의 (원문 위치, 화면 세로 위치) 기준점
    fn anchors(&mut self, i: usize, viewer_top: f32, bottom: f32, len: usize) -> Vec<(usize, f32)> {
        let mut anchors = vec![(0, viewer_top)];
        for sp in &viewer_cache(&mut self.cache, &segment_id(i)).split_points {
            anchors.push((sp.src_span.start, viewer_top + sp.vstart.y));
            anchors.push((sp.src_span.end, viewer_top + sp.vend.y));
        }
        anchors.push((len, bottom));
        anchors
    }

    /// `cursor_span`의 반대: 화면 세로 위치 `y`에 그려진 곳의 원문 줄 (블록 단위로 어림한다).
    fn line_at(&mut self, y: f32, spans: &[[f32; 3]]) -> usize {
        // 첫 조각보다 위(머리말 표 등)면 문서의 첫 줄
        let Some(i) = spans.partition_point(|s| s[0] <= y).checked_sub(1) else { return 0 };
        let [_, viewer_top, bottom] = spans[i];
        let line0 = self.body_line0 + self.seg_lines.get(i).copied().unwrap_or(0);
        let len = match self.segments.get(i) {
            Some(Segment::Normal(md) | Segment::Pending(md) | Segment::Table(md, _)) => md.len(),
            Some(Segment::Image(_)) | None => return line0,
        };
        let anchors = self.anchors(i, viewer_top, bottom, len);
        let offset = doc::interpolate_offset(&anchors, y).min(len);
        match self.segments.get(i) {
            Some(Segment::Normal(md) | Segment::Pending(md) | Segment::Table(md, _)) => line0 + md.as_bytes()[..offset].iter().filter(|&&b| b == b'\n').count(),
            _ => line0,
        }
    }

    /// 보기와 편집을 오갈 때 본문(보기 화면이나 미리보기)을 보던 줄에 맞춘다.
    /// 평소에는 지금 맨 위에 보이는 줄을 적어 둔다.
    fn sync_body_view(&mut self, ui: &egui::Ui, content_top: f32, spans: &[[f32; 3]]) {
        let Some((line, left)) = self.sync_body.take() else {
            self.body_line = Some(self.line_at(ui.clip_rect().top() + SYNC_PROBE, spans));
            return;
        };
        let (mut y, _) = self.cursor_span(line, content_top, spans);
        // 문서의 처음이면 위 여백까지 다 보이게 맨 위로
        if y - content_top < 1.0 {
            y -= 60.0;
        }
        let target = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), y..=y + FOLLOW_LINE);
        ui.scroll_to_rect_animation(target, Some(egui::Align::TOP), egui::style::ScrollAnimation::none());
        // 표 같은 것은 한 프레임 뒤에 자리가 잡히므로 한 번 더 맞춘다
        if left > 1 {
            self.sync_body = Some((line, left - 1));
        }
        self.body_line = Some(line);
        ui.ctx().request_repaint();
    }

    /// 미리보기 오른쪽 위의 '따라가기' 표시. 켜져 있으면 반투명하게 떠 있다가 미리보기를 옮기는 순간 밝아진다.
    /// 누르면 켜고 끈다 (설정 창의 체크 상자와 같은 값).
    fn follow_badge(&mut self, ui: &mut egui::Ui, pane: egui::Rect) {
        let on = self.follow_cursor;
        let text = if on { tr("● 따라가기", "● Follow") } else { tr("○ 따라가기 꺼짐", "○ Follow off") };
        let font = egui::TextStyle::Small.resolve(ui.style());
        let galley = ui.painter().layout_no_wrap(text.to_owned(), font, egui::Color32::PLACEHOLDER);
        let size = galley.size() + egui::vec2(16.0, 8.0);
        // 세로 스크롤 막대를 가리지 않게 안쪽으로 들인다
        let rect = egui::Rect::from_min_size(egui::pos2(pane.right() - size.x - 18.0, pane.top() + 6.0), size);
        let resp = ui
            .interact(rect, ui.scope_id().with("follow-badge"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tr(
                "편집 칸의 커서가 있는 곳으로 미리보기를 옮깁니다. 눌러서 켜거나 끕니다. (설정에서도 바꿀 수 있습니다)",
                "Moves the preview to where the cursor is in the editor. Click to turn it on or off. (Also in Settings)",
            ));
        if resp.clicked() {
            self.follow_cursor = !on;
            // 표시를 눌러도 쓰던 자리에서 계속 칠 수 있게 편집 칸으로 포커스를 돌려준다
            self.focus_editor = true;
        }
        // 방금 미리보기를 옮겼으면 밝혔다가 서서히 되돌린다
        let flash = self.follow_flash.map_or(0.0, |t| (1.0 - t.elapsed().as_secs_f32() / FOLLOW_FLASH).max(0.0));
        if on && flash > 0.0 {
            ui.ctx().request_repaint();
        }
        let hover = if resp.hovered() { 0.2 } else { 0.0 };
        let (fill, ink, alpha) = if on {
            (ui.visuals().selection.bg_fill, ui.visuals().strong_text_color(), 0.55 + 0.45 * flash)
        } else {
            (ui.visuals().widgets.inactive.bg_fill, ui.visuals().text_color(), 0.5)
        };
        let alpha = (alpha + hover).min(1.0);
        ui.painter().rect_filled(rect, 10.0, fill.gamma_multiply(alpha));
        if on && flash > 0.0 {
            // 옮기는 순간에는 테두리에 불이 들어온다
            let glow = egui::Stroke::new(1.5, ui.visuals().selection.stroke.color.gamma_multiply(flash));
            ui.painter().rect_stroke(rect, 10.0, glow, egui::StrokeKind::Outside);
        }
        ui.painter().galley(rect.min + egui::vec2(8.0, 4.0), galley, ink.gamma_multiply((alpha + 0.2).min(1.0)));
    }

    /// 본문 `line`번째 줄의 이미지 크기를 원문에 적는다 (`None`이면 크기 표시를 지운다).
    fn apply_resize(&mut self, line: usize, size: doc::ImageSize) {
        if self.editing {
            doc::rewrite_line(&mut self.buffer, self.body_line0 + line, |l| doc::set_image_size(l, size));
        }
    }

    /// 한 줄에 혼자 있는 이미지. 편집 중이면 오른쪽 아래 손잡이를 끌어 크기를 바꾼다.
    fn image_block(&mut self, ui: &mut egui::Ui, img: &doc::ImageRef) {
        let note = |ui: &mut egui::Ui, msg: String| {
            ui.label(egui::RichText::new(msg).weak());
        };
        let cur = self.current.clone().unwrap_or_default();
        let uri = match doc::resolve_image(&self.root, &cur, &img.url) {
            doc::ImageSrc::Web(u) | doc::ImageSrc::Other(u) => u,
            doc::ImageSrc::File(p) => {
                if !p.is_file() {
                    note(ui, trf!("이미지를 찾을 수 없음: {}", "Image not found: {}", img.url));
                    return;
                }
                doc::file_uri(&p)
            }
        };
        let texture = match ui.ctx().try_load_texture(&uri, egui::TextureOptions::default(), egui::load::SizeHint::default()) {
            Ok(egui::load::TexturePoll::Ready { texture }) => texture,
            Ok(egui::load::TexturePoll::Pending { .. }) => {
                // 새로고침으로 다시 읽는 중이면 자리를 그대로 두어 화면이 튀지 않게 한다
                if let Some(&size) = self.image_sizes.get(&img.line) {
                    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    ui.put(rect, egui::Spinner::new());
                    return;
                }
                ui.horizontal(|ui| {
                    ui.spinner();
                    note(ui, trf!("이미지를 불러오는 중: {}", "Loading image: {}", img.url));
                });
                return;
            }
            Err(e) => {
                note(ui, trf!("이미지를 불러오지 못함: {} ({e})", "Could not load image: {} ({e})", img.url));
                return;
            }
        };
        let orig = texture.size;
        if orig.x < 1.0 || orig.y < 1.0 {
            return;
        }
        let avail = ui.available_width().max(MIN_IMAGE);
        let ratio = orig.y / orig.x;
        // 원문에 적힌 크기. 미리보기 폭보다 넓으면 비율을 지키며 줄여서 보여 준다.
        let base = match img.size {
            Some((w, h)) => {
                let w = (w as f32).max(MIN_IMAGE);
                let h = h.map(|h| (h as f32).max(MIN_IMAGE)).unwrap_or(w * ratio);
                egui::vec2(w, h) * (avail / w).min(1.0)
            }
            None => egui::vec2(1.0, ratio) * orig.x.min(avail),
        };
        let dragging = self.resizing.filter(|(line, _)| *line == img.line).map(|(_, s)| s);
        let size = dragging.unwrap_or(base);
        self.image_sizes.insert(img.line, size);
        // svg는 보여 주는 크기로 다시 그려야 키워도 흐려지지 않는다. 끄는 동안에는 매번 다시 그리지 않는다.
        let texture = if dragging.is_none() && egui::load::has_extension(&uri, "svg") {
            let ppp = ui.ctx().pixels_per_point();
            let px = |v: f32| ((v * ppp).round() as u32).clamp(1, MAX_SVG_PIXELS);
            let hint = egui::load::SizeHint::Size { width: px(size.x), height: px(size.y), maintain_aspect_ratio: false };
            match ui.ctx().try_load_texture(&uri, egui::TextureOptions::default(), hint) {
                Ok(egui::load::TexturePoll::Ready { texture }) => texture,
                _ => texture,
            }
        } else {
            texture
        };
        let resp = ui.add(egui::Image::from_texture(texture).maintain_aspect_ratio(false).fit_to_exact_size(size));
        let rect = resp.rect;
        if !img.alt.is_empty() {
            resp.on_hover_text(&img.alt);
        }
        if !self.editing {
            return;
        }

        let accent = ui.visuals().selection.bg_fill;
        if dragging.is_some() || ui.rect_contains_pointer(rect) {
            ui.painter().rect_stroke(rect, 0, egui::Stroke::new(1.0, accent), egui::StrokeKind::Inside);
        }
        let c = rect.center();
        let len = |extent: f32| (extent * 0.3).clamp(8.0, 28.0);
        let grips = [
            (
                Grip::Corner,
                egui::Rect::from_min_max(rect.max - egui::vec2(IMAGE_HANDLE, IMAGE_HANDLE), rect.max),
                egui::CursorIcon::ResizeNwSe,
                tr("끌어서 크기 조절 (비율 유지) · 더블클릭하면 원본 크기", "Drag to resize (keep ratio) · double-click for original size"),
            ),
            (
                Grip::Right,
                egui::Rect::from_center_size(egui::pos2(rect.right() - 4.0, c.y), egui::vec2(8.0, len(rect.height()))),
                egui::CursorIcon::ResizeHorizontal,
                tr("끌어서 가로만 조절 · 더블클릭하면 원본 크기", "Drag to change width only · double-click for original size"),
            ),
            (
                Grip::Bottom,
                egui::Rect::from_center_size(egui::pos2(c.x, rect.bottom() - 4.0), egui::vec2(len(rect.width()), 8.0)),
                egui::CursorIcon::ResizeVertical,
                tr("끌어서 세로만 조절 · 더블클릭하면 원본 크기", "Drag to change height only · double-click for original size"),
            ),
        ];
        for (k, (grip, area, cursor, tip)) in grips.into_iter().enumerate() {
            let h = ui.interact(area, egui::Id::unique(("image-resize", img.line, k)), egui::Sense::click_and_drag()).on_hover_cursor(cursor);
            let active = h.dragged() || h.hovered();
            ui.painter().rect_filled(area, 2, if active { accent } else { accent.gamma_multiply(0.7) });
            ui.painter().rect_stroke(area, 2, egui::Stroke::new(1.0, egui::Color32::WHITE), egui::StrokeKind::Inside);
            if h.dragged() {
                ui.ctx().set_cursor_icon(cursor);
                if let Some(p) = h.interact_pointer_pos() {
                    let w = (p.x - rect.left()).clamp(MIN_IMAGE, avail).round();
                    let tall = (p.y - rect.top()).clamp(MIN_IMAGE, MAX_IMAGE_HEIGHT).round();
                    let new = match grip {
                        Grip::Corner => egui::vec2(w, (w * base.y / base.x).round().max(1.0)),
                        Grip::Right => egui::vec2(w, base.y.round()),
                        Grip::Bottom => egui::vec2(base.x.round(), tall),
                    };
                    self.resizing = Some((img.line, new));
                }
            } else {
                h.clone().on_hover_text(tip);
            }
            if h.drag_stopped() {
                if let Some((line, s)) = self.resizing.take() {
                    // 원본 비율 그대로면 가로만 적는다
                    let proportional = (s.y - s.x * ratio).abs() <= 1.0;
                    self.resized = Some((line, Some((s.x as u32, (!proportional).then_some(s.y as u32)))));
                }
            }
            if h.double_clicked() {
                self.resizing = None;
                self.resized = Some((img.line, None));
            }
        }
        if dragging.is_some() {
            // 끄는 동안 크기를 보여 준다
            let text = format!("{:.0} x {:.0} px", size.x, size.y);
            let galley = ui.painter().layout_no_wrap(text, egui::FontId::proportional(13.0), egui::Color32::WHITE);
            let tag = egui::Rect::from_min_size(rect.left_top() + egui::vec2(6.0, 6.0), galley.size() + egui::vec2(8.0, 4.0));
            ui.painter().rect_filled(tag, 3, egui::Color32::from_black_alpha(180));
            ui.painter().galley(tag.min + egui::vec2(4.0, 2.0), galley, egui::Color32::WHITE);
        }
    }

    // ------------------------------------------------------------------
    // 대화 창

    fn dialogs(&mut self, ctx: &egui::Context) {
        self.confirm_dialog(ctx);
        self.picker_dialog(ctx);
        self.new_doc_dialog(ctx);
        self.import_dialog(ctx);
        self.image_dialog(ctx);
        self.settings_dialog(ctx);
        self.delete_dialog(ctx);
    }

    /// 지우기 전에 무엇이 사라지는지 보여 주고 묻는다.
    fn delete_dialog(&mut self, ctx: &egui::Context) {
        let Some(form) = self.delete_form.as_ref() else { return };
        let (mut go, mut cancel) = (false, false);
        let resp = egui::Modal::new(egui::Id::unique("delete-form")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.heading(tr("삭제", "Delete"));
            if form.is_dir {
                ui.label(trf!("{}/ 폴더와 그 안의 파일 {}개를 휴지통으로 보냅니다.", "The folder {}/ and the {} file(s) in it will be moved to the Recycle Bin.", form.path, form.file_count));
            } else {
                ui.label(trf!("{} 문서를 휴지통으로 보냅니다.", "{} will be moved to the Recycle Bin.", form.path));
            }
            ui.label(egui::RichText::new(tr("휴지통에서 되살릴 수 있습니다.", "You can restore it from the Recycle Bin.")).weak().small());
            if form.unsaved {
                ui.colored_label(egui::Color32::from_rgb(0xd0, 0x5a, 0x40), tr("저장하지 않은 변경이 있습니다. 삭제하면 사라집니다.", "There are unsaved changes. They will be lost if you delete this."));
            }
            if !form.linked.is_empty() {
                ui.add_space(6.0);
                ui.label(trf!("이것을 링크한 문서 {}개 (삭제하면 그 링크는 '아직 없는 문서'로 표시됩니다)", "{} document(s) link to this (after deleting, those links show as 'not created yet')", form.linked.len()));
                egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                    for l in &form.linked {
                        ui.label(egui::RichText::new(l).weak());
                    }
                });
            }
            if let Some(e) = &form.error {
                ui.colored_label(egui::Color32::from_rgb(0xd0, 0x5a, 0x40), e);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr("휴지통으로 보내기", "Move to Recycle Bin")).clicked() {
                    go = true;
                }
                if ui.button(tr("취소", "Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
        if go {
            self.confirm_delete();
        } else if cancel || resp.should_close() {
            self.delete_form = None;
        }
    }

    /// 프로젝트 밖의 이미지를 복사해서 넣을지, 원래 경로 그대로 넣을지 묻는다.
    fn image_dialog(&mut self, ctx: &egui::Context) {
        let Some(form) = self.image_form.as_mut() else { return };
        let mut choice = None;
        let mut cancel = false;
        let resp = egui::Modal::new(egui::Id::unique("image-insert")).show(ctx, |ui| {
            ui.set_width(500.0);
            ui.heading(tr("프로젝트 밖의 이미지", "Images outside the project"));
            ui.label(tr("아래 이미지는 프로젝트 폴더 밖에 있습니다. 어떻게 넣을까요?", "These images are outside the project folder. How should they be inserted?"));
            egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                for s in &form.outside {
                    ui.label(egui::RichText::new(s).weak());
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(tr("복사할 폴더", "Copy to folder"));
                ui.add(egui::TextEdit::singleline(&mut form.folder).hint_text(tr("(최상위)", "(top level)")).desired_width(320.0));
            });
            ui.label(egui::RichText::new(tr("복사: 위 폴더로 복사하고 상대 경로로 링크합니다. 원본은 그대로 둡니다.", "Copy: copies into the folder above and links by relative path. The original is left untouched.")).weak().small());
            ui.label(
                egui::RichText::new(tr("그대로: 복사하지 않고 원래 경로로 링크합니다. 원본을 옮기거나 지우면 보이지 않고, 다른 PC에서도 보이지 않습니다.", "Keep path: links to the original location without copying. The image disappears if the original is moved or deleted, and it will not show on another PC."))
                    .weak()
                    .small(),
            );
            if let Some(e) = &form.error {
                ui.colored_label(egui::Color32::from_rgb(0xd0, 0x5a, 0x40), e);
            }
            ui.add_space(6.0);
            ui.checkbox(&mut form.remember, tr("다음부터 묻지 않고 이 선택 사용 (위쪽 메뉴의 설정에서 바꿀 수 있음)", "Don't ask again, use this choice (change it in Settings on the menu bar)"));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(tr("복사해서 넣기", "Copy and insert")).clicked() {
                    choice = Some(true);
                }
                if ui.button(tr("원래 경로 그대로 넣기", "Insert with original path")).clicked() {
                    choice = Some(false);
                }
                if ui.button(tr("취소", "Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
        if let Some(copy) = choice {
            self.answer_image_form(copy);
        } else if cancel || resp.should_close() {
            self.image_form = None;
        }
    }

    /// 확인 창의 선택대로 이미지를 넣는다. '다음부터 묻지 않기'를 골랐으면 설정에 남긴다.
    fn answer_image_form(&mut self, copy: bool) {
        let Some(mut form) = self.image_form.take() else { return };
        match self.place_images(&form.paths, copy, &form.folder) {
            Ok(()) => {
                if form.remember {
                    self.outside_image = if copy { OutsideImage::Copy } else { OutsideImage::Keep };
                }
            }
            Err(e) => {
                form.error = Some(e);
                self.image_form = Some(form);
            }
        }
    }

    fn settings_dialog(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let mut close = false;
        let resp = egui::Modal::new(egui::Id::unique("settings")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.heading(tr("설정", "Settings"));
            ui.add_space(6.0);
            ui.label(tr("언어", "Language"));
            ui.horizontal(|ui| {
                let choices = [
                    (lang::Choice::System, tr("시스템 기본", "System default")),
                    (lang::Choice::Ko, "한국어"),
                    (lang::Choice::En, "English"),
                ];
                for (choice, label) in choices {
                    if ui.radio_value(&mut self.lang_choice, choice, label).changed() {
                        lang::set(self.lang_choice.resolve());
                    }
                }
            });
            ui.add_space(10.0);
            ui.label(tr("프로젝트 폴더 밖의 이미지를 넣을 때", "When inserting an image from outside the project folder"));
            ui.radio_value(&mut self.outside_image, OutsideImage::Ask, tr("매번 묻기", "Ask every time"));
            ui.radio_value(&mut self.outside_image, OutsideImage::Copy, tr("묻지 않고 프로젝트로 복사", "Copy into the project without asking"));
            ui.radio_value(&mut self.outside_image, OutsideImage::Keep, tr("묻지 않고 원래 경로 그대로 링크", "Link to the original path without asking"));
            ui.add_space(10.0);
            ui.label(tr("이미지를 복사할 폴더 (문서가 있는 폴더 아래)", "Folder to copy images into (under the document's folder)"));
            ui.add(egui::TextEdit::singleline(&mut self.image_folder_draft).hint_text(tr("(문서와 같은 폴더)", "(same folder as the document)")).desired_width(240.0));
            match doc::validate_folder(&self.image_folder_draft) {
                Ok(f) => {
                    self.image_folder = f;
                    if self.current.is_some() {
                        ui.label(egui::RichText::new(trf!("지금 문서라면: {}/", "For the current document: {}/", self.default_image_folder())).weak().small());
                    }
                }
                Err(e) => {
                    ui.colored_label(egui::Color32::from_rgb(0xd0, 0x5a, 0x40), e);
                }
            }
            ui.add_space(10.0);
            ui.checkbox(&mut self.follow_cursor, tr("편집 위치를 미리보기가 따라가기", "Preview follows the cursor while editing"));
            ui.label(
                egui::RichText::new(tr(
                    "편집 화면에서 커서를 옮기면 미리보기가 그 부분을 보여 줍니다. 미리보기 오른쪽 위의 표시를 눌러도 켜고 끌 수 있습니다.",
                    "In the edit screen, moving the cursor brings that part into view in the preview. The badge at the top right of the preview toggles it too.",
                ))
                .weak()
                .small(),
            );
            ui.add_space(10.0);
            if ui.button(tr("닫기", "Close")).clicked() {
                close = true;
            }
        });
        if close || resp.should_close() {
            self.settings_open = false;
            self.image_folder_draft = self.image_folder.clone();
        }
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(action) = self.confirm.clone() else { return };
        let mut choice = None;
        let resp = egui::Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.heading(tr("저장하지 않은 변경이 있습니다", "Unsaved changes"));
            ui.label(self.current.as_deref().unwrap_or(""));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr("저장", "Save")).clicked() {
                    choice = Some(0);
                }
                if ui.button(tr("저장 안 함", "Don't save")).clicked() {
                    choice = Some(1);
                }
                if ui.button(tr("취소", "Cancel")).clicked() {
                    choice = Some(2);
                }
            });
        });
        if resp.should_close() && choice.is_none() {
            choice = Some(2);
        }
        match choice {
            Some(0) => {
                self.confirm = None;
                if self.save(false) {
                    self.finish_confirmed(ctx, action);
                }
            }
            Some(1) => {
                self.confirm = None;
                self.buffer = self.source.clone();
                self.finish_confirmed(ctx, action);
            }
            Some(_) => self.confirm = None,
            None => {}
        }
    }

    /// 창의 X 버튼과 같다: 저장하지 않은 변경이 있으면 `logic`이 닫기를 멈추고 저장 확인 창을 띄운다.
    fn request_exit(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn finish_confirmed(&mut self, ctx: &egui::Context, action: Action) {
        let closing = matches!(action, Action::Close);
        self.perform(action);
        if closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn picker_dialog(&mut self, ctx: &egui::Context) {
        let Some(picker) = self.picker.as_mut() else { return };
        let q = picker.query.trim().to_lowercase();
        let matches: Vec<String> = self
            .files
            .iter()
            .filter(|f| Some(f.as_str()) != self.current.as_deref())
            .filter(|f| {
                q.is_empty()
                    || f.to_lowercase().contains(&q)
                    || self.titles.get(*f).is_some_and(|t| t.to_lowercase().contains(&q))
            })
            .cloned()
            .collect();
        let mut chosen = None;
        let resp = egui::Modal::new(egui::Id::unique("picker")).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.heading(tr("링크할 문서", "Link to document"));
            let (down, up, enter) = ui.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                )
            });
            let edit = ui.add(egui::TextEdit::singleline(&mut picker.query).hint_text(tr("이름이나 제목으로 찾기", "Find by name or title")).desired_width(f32::INFINITY));
            if picker.focus {
                picker.focus = false;
                edit.request_focus();
            }
            if edit.changed() {
                picker.sel = 0;
            }
            if !matches.is_empty() {
                if down {
                    picker.sel = (picker.sel + 1).min(matches.len() - 1);
                }
                if up {
                    picker.sel = picker.sel.saturating_sub(1);
                }
                picker.sel = picker.sel.min(matches.len() - 1);
                if enter {
                    chosen = Some(matches[picker.sel].clone());
                }
            }
            if !picker.label.is_empty() {
                ui.label(egui::RichText::new(trf!("링크 이름: {}", "Link text: {}", picker.label)).weak());
            }
            ui.separator();
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                if matches.is_empty() {
                    ui.label(egui::RichText::new(tr("찾는 문서가 없습니다.", "No matching documents.")).weak());
                }
                for (i, f) in matches.iter().enumerate() {
                    let title = self.titles.get(f).map(String::as_str).unwrap_or_else(|| doc::file_stem(f));
                    let r = ui.selectable_label(i == picker.sel, format!("{title}    {f}"));
                    if i == picker.sel && (up || down) {
                        r.scroll_to_me(None);
                    }
                    if r.clicked() {
                        chosen = Some(f.clone());
                    }
                }
            });
            ui.add_space(4.0);
            ui.label(egui::RichText::new(tr("↑↓ 고르기 · Enter 넣기 · Esc 닫기", "↑↓ choose · Enter insert · Esc close")).weak().small());
        });
        if let Some(f) = chosen {
            self.insert_link(&f);
        } else if resp.should_close() {
            self.picker = None;
            self.focus_editor = true;
        }
    }

    fn folder_choices(&self) -> Vec<String> {
        fn walk(d: &doc::Dir, out: &mut Vec<String>) {
            for c in &d.dirs {
                out.push(c.path.clone());
                walk(c, out);
            }
        }
        let mut out = vec![String::new()];
        walk(&self.tree, &mut out);
        out
    }

    fn new_doc_dialog(&mut self, ctx: &egui::Context) {
        if self.new_doc.is_none() {
            return;
        }
        let folders = self.folder_choices();
        let root = self.root.clone();
        let Some(form) = self.new_doc.as_mut() else { return };
        let mut create = false;
        let mut cancel = false;
        let resp = egui::Modal::new(egui::Id::unique("new_doc")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.heading(tr("새 문서", "New document"));
            if let Some(intro) = &form.intro {
                ui.label(intro);
                ui.add_space(4.0);
            }
            egui::Grid::new("new_doc_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label(tr("폴더", "Folder"));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut form.folder).hint_text(tr("(최상위)", "(top level)")).desired_width(250.0));
                    egui::ComboBox::from_id_salt("folder_pick").selected_text(tr("고르기", "Choose")).show_ui(ui, |ui| {
                        for f in &folders {
                            let label = if f.is_empty() { tr("(최상위)", "(top level)") } else { f };
                            if ui.selectable_label(*f == form.folder, label).clicked() {
                                form.folder = f.clone();
                            }
                        }
                    });
                });
                ui.end_row();
                ui.label(tr("이름", "Name"));
                let name = ui.add(egui::TextEdit::singleline(&mut form.name).hint_text(tr("예: my-note (.md는 자동)", "e.g. my-note (.md is added)")).desired_width(250.0));
                if form.focus {
                    form.focus = false;
                    name.request_focus();
                }
                if name.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    create = true;
                }
                ui.end_row();
            });
            let template = doc::validate_folder(&form.folder).ok().map(|f| root.join(f).join("_template.md"));
            if template.is_some_and(|t| t.is_file()) {
                ui.checkbox(&mut form.use_template, tr("이 폴더의 _template.md로 시작", "Start from this folder's _template.md"));
            }
            if let Some(e) = &form.error {
                ui.colored_label(egui::Color32::from_rgb(0xd0, 0x5a, 0x40), e);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(tr("만들기", "Create")).clicked() {
                    create = true;
                }
                if ui.button(tr("취소", "Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
        if create {
            self.create_doc();
        } else if cancel || resp.should_close() {
            self.new_doc = None;
        }
    }

    fn import_dialog(&mut self, ctx: &egui::Context) {
        if self.import.is_none() {
            return;
        }
        let folders = self.folder_choices();
        let Some(form) = self.import.as_mut() else { return };
        let mut go = false;
        let mut cancel = false;
        let resp = egui::Modal::new(egui::Id::unique("import")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading(tr("프로젝트로 가져오기", "Import into project"));
            ui.label(tr("아래 파일을 프로젝트 폴더로 복사합니다. 원본은 그대로 둡니다.", "These files will be copied into the project folder. The originals are left untouched."));
            egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                for s in &form.sources {
                    ui.label(egui::RichText::new(s.display().to_string()).weak());
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(tr("넣을 폴더", "Destination folder"));
                ui.add(egui::TextEdit::singleline(&mut form.folder).hint_text(tr("(최상위)", "(top level)")).desired_width(220.0));
                egui::ComboBox::from_id_salt("import_folder").selected_text(tr("고르기", "Choose")).show_ui(ui, |ui| {
                    for f in &folders {
                        let label = if f.is_empty() { tr("(최상위)", "(top level)") } else { f };
                        if ui.selectable_label(*f == form.folder, label).clicked() {
                            form.folder = f.clone();
                        }
                    }
                });
            });
            ui.label(egui::RichText::new(tr("같은 이름이 있으면 '이름 (2).md'처럼 번호를 붙입니다. 문서 안의 그림 파일은 복사하지 않습니다.", "If the name is taken, a number is added, like 'name (2).md'. Images used in the documents are not copied.")).weak().small());
            if let Some(e) = &form.error {
                ui.colored_label(egui::Color32::from_rgb(0xd0, 0x5a, 0x40), e);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(tr("가져오기", "Import")).clicked() {
                    go = true;
                }
                if ui.button(tr("취소", "Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
        if go {
            self.do_import();
        } else if cancel || resp.should_close() {
            self.import = None;
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let name = self.current.as_deref().and_then(|c| c.rsplit('/').next()).unwrap_or("");
        let dirty = if self.is_dirty() { "● " } else { "" };
        let title = if name.is_empty() { app_title().to_string() } else { format!("{dirty}{name} — {}", app_title()) };
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }
}

impl eframe::App for Viewer {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && self.is_dirty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm = Some(Action::Close);
        }
        self.poll();
        self.handle_input(ctx);
        #[cfg(debug_assertions)]
        self.selftest(ctx);
        self.find_sync();
        ctx.request_repaint_after(Duration::from_secs(1));
    }

    #[cfg(debug_assertions)]
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.selftest_input(raw_input);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.menu_bar(ui);
        if self.closed {
            self.welcome(ui);
        } else {
            self.side_panel(ui);
            self.top_bar(ui);
            if self.find.open {
                self.find_bar(ui);
            }
            if self.find.hits_open {
                self.find_results(ui);
            }
            self.content(ui);
        }
        self.dialogs(&ctx);
        if !self.closed {
            self.intercept_links(&ctx);
        }
        self.update_title(&ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("theme", if self.dark { "dark".into() } else { "light".into() });
        storage.set_string("split", self.split.to_string());
        storage.set_string("follow_cursor", if self.follow_cursor { "on" } else { "off" }.into());
        storage.set_string("outside_image", self.outside_image.key().into());
        storage.set_string("image_folder", self.image_folder.clone());
        storage.set_string("lang", self.lang_choice.key().into());
        storage.set_string("tree_root", self.root.to_string_lossy().into_owned());
        // 다음 실행에서 다시 열 폴더. 닫고 끝냈으면 비워 둔다
        storage.set_string("last_folder", if self.closed { String::new() } else { self.root.to_string_lossy().into_owned() });
        let mut open: Vec<&str> = self.open_dirs.iter().map(String::as_str).collect();
        open.sort_unstable();
        storage.set_string("tree_open", open.join("\n"));
    }
}

/// 파일 목록·수정 시각·빈 폴더로 만든 지문. 바뀌면 목록을 다시 만든다.
/// 미리보기 조각마다 따로 두는 표시기 이름 (찾은 곳 강조가 조각별로 기억된다)
fn segment_id(i: usize) -> egui::Id {
    egui::Id::unique(("mdedit-segment", i))
}

/// 미리보기에서 찾은 곳의 바탕색: (찾은 곳, 지금 가리키는 곳)
fn find_colors(dark: bool) -> (egui::Color32, egui::Color32) {
    if dark {
        (egui::Color32::from_rgb(0x5c, 0x4a, 0x12), egui::Color32::from_rgb(0xa8, 0x5a, 0x00))
    } else {
        (egui::Color32::from_rgb(0xff, 0xec, 0x99), egui::Color32::from_rgb(0xff, 0xb3, 0x47))
    }
}

/// 편집 영역에서 글 위에 덧칠하는 반투명 색: (찾은 곳, 지금 가리키는 곳)
fn find_overlay_colors() -> (egui::Color32, egui::Color32) {
    (egui::Color32::from_rgba_unmultiplied(0xff, 0xc8, 0x00, 70), egui::Color32::from_rgba_unmultiplied(0xff, 0x8c, 0x00, 120))
}

fn md_viewer<'a>(scheme: &str, dark: bool) -> CommonMarkViewer<'a> {
    let (mark, current) = find_colors(dark);
    CommonMarkViewer::new().default_implicit_uri_scheme(scheme.to_string()).search_match_color(mark).search_active_match_color(current)
}

fn tree_signature(root: &Path, files: &[String], empty_dirs: &[String]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    doc::signature(root, files).hash(&mut h);
    empty_dirs.hash(&mut h);
    h.finish()
}

/// 목록 안의 제자리 이름 입력 칸. Enter나 다른 곳 클릭은 확정, Esc는 취소.
fn rename_box(ui: &mut egui::Ui, form: &mut NameForm, done: &mut Option<bool>) {
    let id = egui::Id::unique("tree-rename");
    let mut out = egui::TextEdit::singleline(&mut form.name).id(id).desired_width(f32::INFINITY).show(ui);
    let resp = out.response.response.clone();
    if resp.changed() {
        form.error = None;
    }
    if form.focus {
        form.focus = false;
        resp.request_focus();
        resp.scroll_to_me(Some(egui::Align::Center));
        // 탐색기처럼 확장자를 뺀 이름 부분만 선택해 둔다
        let all = form.name.chars().count();
        let stem = if form.is_dir { all } else { form.name.rfind('.').filter(|i| *i > 0).map_or(all, |i| form.name[..i].chars().count()) };
        out.state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(stem))));
        out.state.store(ui.ctx(), id);
    } else if resp.lost_focus() {
        let (enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        // 이름이 잘못됐다고 알린 뒤 고치지 않고 다른 곳을 누르면 그만둔다
        *done = Some(!esc && (enter || form.error.is_none()));
    }
}

/// 자리가 모자라면 앞쪽을 `…`로 줄인다. 뒤쪽 몇 글자도 못 보여 줄 만큼 좁으면 `None`.
fn elide_front(ui: &egui::Ui, text: &str, room: f32) -> Option<String> {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let width = |s: String| ui.painter().layout_no_wrap(s, font.clone(), egui::Color32::WHITE).size().x;
    if width(text.to_string()) <= room {
        return Some(text.to_string());
    }
    let chars: Vec<char> = text.chars().collect();
    let tail = |cut: usize| format!("…{}", chars[cut..].iter().collect::<String>());
    let (mut lo, mut hi) = (1, chars.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        if width(tail(mid)) <= room {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    (chars.len() - lo >= 12).then(|| tail(lo))
}

/// 목록을 한 줄씩 그린다. 폴더는 화살표를 눌러야 접히고, 이름을 누르면 선택만 된다.
fn show_rows(ui: &mut egui::Ui, rows: &[doc::Row], t: &mut TreeView) {
    let row_h = ui.spacing().interact_size.y;
    let gap = ui.spacing().item_spacing.y;
    let left = ui.cursor().left();
    let guide = ui.visuals().widgets.noninteractive.bg_stroke;
    let warn = egui::Color32::from_rgb(0xd0, 0x5a, 0x40);
    for row in rows {
        let renaming = t.rename.as_ref().is_some_and(|r| r.is_dir == row.is_dir && r.target == row.path);
        let selected = t.selected.is_some_and(|(p, d)| p == row.path && d == row.is_dir);
        let name = row.path.rsplit('/').next().unwrap_or(&row.path);
        let line = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(row.depth as f32 * TREE_INDENT);
            if row.is_dir {
                let (rect, arrow) = ui.allocate_exact_size(egui::vec2(TREE_INDENT, row_h), egui::Sense::click());
                let open = t.all_open || t.open.contains(&row.path);
                let icon = arrow.clone().with_new_rect(egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(ui.spacing().icon_width * 0.7)));
                egui::collapsing_header::paint_default_icon(ui, if open { 1.0 } else { 0.0 }, &icon);
                if arrow.clicked() {
                    t.toggle = Some(row.path.clone());
                    t.clicked = true;
                }
            }
            if renaming {
                let TreeView { rename, rename_done, .. } = &mut *t;
                if let Some(form) = rename.as_mut() {
                    rename_box(ui, form, rename_done);
                }
                return None;
            }
            let mut text = egui::RichText::new(if row.is_dir { format!("{name}/") } else { name.to_string() });
            if !selected && !row.is_dir && row.path == t.current {
                // 열려 있는 문서는 선택돼 있지 않아도 알아볼 수 있게 한다
                text = text.strong();
            }
            if selected && !t.focus {
                let dim = ui.visuals().selection.bg_fill.gamma_multiply(0.45);
                ui.visuals_mut().selection.bg_fill = dim;
            }
            Some(ui.selectable_label(selected, text).on_hover_text(&row.path))
        });
        if let Some(resp) = line.inner {
            if resp.clicked() || resp.secondary_clicked() {
                t.select = Some((row.path.clone(), row.is_dir));
                t.clicked = true;
            }
            if row.is_dir {
                if resp.double_clicked() {
                    t.toggle = Some(row.path.clone());
                }
            } else if resp.clicked() {
                t.cmd = Some(TreeCmd::Open(row.path.clone()));
            }
            let menu = resp.context_menu(|ui| {
                let folder = if row.is_dir { row.path.clone() } else { doc::dir_of(&row.path).to_string() };
                if ui.button(if row.is_dir { tr("새 문서", "New document") } else { tr("같은 폴더에 새 문서", "New document in this folder") }).clicked() {
                    t.cmd = Some(TreeCmd::NewDoc(folder.clone()));
                    ui.close();
                }
                if row.is_dir && ui.button(tr("새 폴더", "New folder")).clicked() {
                    t.cmd = Some(TreeCmd::NewFolder(folder));
                    ui.close();
                }
                if ui.button(tr("이름 바꾸기 (F2)", "Rename (F2)")).clicked() {
                    t.cmd = Some(TreeCmd::Rename(row.path.clone(), row.is_dir));
                    ui.close();
                }
                if ui.button(tr("탐색기에서 보기", "Show in Explorer")).clicked() {
                    t.cmd = Some(TreeCmd::Reveal(row.path.clone()));
                    ui.close();
                }
                ui.separator();
                if ui.button(tr("삭제 (Delete)", "Delete (Del)")).clicked() {
                    t.cmd = Some(TreeCmd::Delete(row.path.clone(), row.is_dir));
                    ui.close();
                }
            });
            t.menu_open |= menu.is_some();
            if t.scroll_to_selected && selected {
                resp.scroll_to_me(None);
            } else if t.reveal && !t.scroll_to_selected && !row.is_dir && row.path == t.current {
                resp.scroll_to_me(Some(egui::Align::Center));
            }
        }
        // 들여쓴 깊이만큼 세로 안내선
        let rect = line.response.rect;
        for level in 0..row.depth {
            let x = left + (level as f32 + 0.5) * TREE_INDENT;
            ui.painter().vline(x, (rect.top() - gap / 2.0)..=(rect.bottom() + gap / 2.0), guide);
        }
        if renaming {
            if let Some(e) = t.rename.as_ref().and_then(|r| r.error.as_ref()) {
                ui.horizontal(|ui| {
                    ui.add_space((row.depth + usize::from(row.is_dir)) as f32 * TREE_INDENT);
                    ui.label(egui::RichText::new(e).color(warn).small());
                });
            }
        }
    }
}

/// 새로고침 버튼. 둥근 화살표 글자는 한글 글꼴에서 빈 네모로 나와 직접 그린다.
fn refresh_button(ui: &mut egui::Ui, enabled: bool) -> egui::Response {
    let resp = ui.add_enabled(enabled, egui::Button::new("\u{3000}"));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tr("새로고침", "Refresh")));
    let color = if enabled { ui.style().interact(&resp).text_color() } else { ui.visuals().weak_text_color().gamma_multiply(0.5) };
    let (c, r) = (resp.rect.center(), 4.8);
    let at = |deg: f32, r: f32| c + r * egui::Vec2::angled(deg.to_radians());
    // 오른쪽 위를 비운 원과, 시계 방향으로 도는 끝의 화살촉
    let (from, to) = (0.0, 295.0);
    let arc: Vec<egui::Pos2> = (0..=24).map(|k| at(from + (to - from) * k as f32 / 24.0, r)).collect();
    ui.painter().add(egui::Shape::line(arc, egui::Stroke::new(1.4, color)));
    let head = vec![at(to - 6.0, r - 3.2), at(to - 6.0, r + 3.2), at(to + 44.0, r)];
    ui.painter().add(egui::Shape::convex_polygon(head, color, egui::Stroke::NONE));
    resp
}

/// 한글을 그리려고 시스템 글꼴(맑은 고딕 등)을 불러온다.
fn setup_fonts(ctx: &egui::Context) {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let candidates = ["malgun.ttf", "NanumGothic.ttf", "gulim.ttc"];
    let Some(bytes) = candidates.iter().find_map(|n| std::fs::read(Path::new(&windir).join("Fonts").join(n)).ok()) else {
        return;
    };
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("korean".into(), Arc::new(egui::FontData::from_owned(bytes)));
    if let Some(f) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        f.insert(0, "korean".into());
    }
    if let Some(f) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
        f.push("korean".into());
    }
    ctx.set_fonts(fonts);
}
