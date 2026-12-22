//! 디버그 빌드 전용 화면 점검. 릴리스 exe에는 들어가지 않는다.
//!
//! 환경 변수로 화면 상태를 만들고 PNG로 찍은 뒤 끝낸다.
//!   MDEDIT_SHOT=<png 경로>
//!   MDEDIT_STATE=view|edit|type|picker|newdoc|missing|import|confirm|conflict|imgdialog|settings|...
//!   MDEDIT_WAIT_MS=<찍기 전에 기다릴 시간> (웹 이미지처럼 늦게 뜨는 것용)
//! 키 입력 점검(breakkeys)은 실제 입력과 같은 순서로 이벤트를 넣는다. MDEDIT_WAIT_MS=6000 정도로 끝까지 돌 시간을 준다.
//! 따라가기 점검(follow)은 커서를 옮겨 미리보기가 따라오는지 본다. MDEDIT_WAIT_MS=12000 정도를 준다.
//! 스크롤 점검(scrolltop)은 휠 이벤트를 넣는다. MDEDIT_WAIT_MS=9000 정도를 준다.
//! 위치 맞춤 점검(modesync)은 보기와 편집을 오가며 보던 줄이 맞는지 본다. MDEDIT_WAIT_MS=9000 정도를 준다.
//! 새로고침 점검(refresh)은 파일을 밖에서 바꾸고 F5를 누른다. MDEDIT_WAIT_MS=9000 정도를 준다.
//! 찾기 점검(findflows)과 찾기 화면(find-view, find-edit, find-none, find-folder)도 있다.
//! 동작 점검(flows, imgflows)은 MDEDIT_REPORT=<결과 파일>에 적는다. 예시 프로젝트(examples/ko)의 복사본에서만 돌릴 것.
use crate::{Action, DeleteForm, ImageForm, ImportForm, OutsideImage, TreeCmd, Viewer};
use eframe::egui;
use std::sync::atomic::{AtomicU32, Ordering};

static FRAME: AtomicU32 = AtomicU32::new(0);
static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
static SHOT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl Viewer {
    /// 목록의 선택과 방향키 동작을 돌려 본다. 시험 파일 하나가 실제 휴지통으로 간다.
    fn run_key_flows(&mut self) {
        use crate::doc::TreeKey::{Down, End, Home, Left, Right, Up};
        let mut out = Vec::new();
        let mut check = |name: &str, ok: bool, detail: String| out.push(format!("{} {name}: {detail}", if ok { "OK  " } else { "FAIL" }));
        let sel = |v: &Viewer| v.selected.as_ref().map(|(p, d)| format!("{p}{}", if *d { "/" } else { "" })).unwrap_or_default();
        let root = self.root.clone();
        let jeju = "wiki/places/jeju";
        let hallasan = format!("{jeju}/hallasan.md");

        // 문서를 열면 그 문서가 선택되고 상위 폴더가 펼쳐져 있다
        check("start", sel(self) == hallasan && self.open_dirs.contains(jeju), sel(self));
        self.tree_key(Up);
        let first = sel(self);
        self.tree_key(Up);
        check("up", first == format!("{jeju}/aewol.md") && sel(self) == format!("{jeju}/"), format!("{first} -> {}", sel(self)));
        // 왼쪽: 펼쳐진 폴더를 접는다. 아래로 가면 접힌 폴더 안은 건너뛴다
        self.tree_key(Left);
        check("left-closes", !self.open_dirs.contains(jeju) && sel(self) == format!("{jeju}/"), sel(self));
        self.tree_key(Down);
        check("down-skips-closed", sel(self) == "wiki/plans/", sel(self));
        // 오른쪽: 접힌 폴더를 펼치고, 한 번 더 누르면 첫 항목으로
        self.tree_key(Up);
        self.tree_key(Right);
        check("right-opens", self.open_dirs.contains(jeju) && sel(self) == format!("{jeju}/"), sel(self));
        self.tree_key(Right);
        check("right-first-child", sel(self) == format!("{jeju}/aewol.md"), sel(self));
        self.tree_key(Right);
        check("right-on-file-stays", sel(self) == format!("{jeju}/aewol.md"), sel(self));
        // 왼쪽: 문서에서는 상위 폴더로, 접힌 폴더에서도 상위 폴더로
        self.tree_key(Left);
        check("left-parent", sel(self) == format!("{jeju}/"), sel(self));
        self.tree_key(Left);
        self.tree_key(Left);
        check("left-closed-parent", sel(self) == "wiki/places/" && !self.open_dirs.contains(jeju), sel(self));
        self.tree_key(Home);
        let home = sel(self);
        self.tree_key(Up);
        check("home", home == "README.md" && sel(self) == home, home.clone());
        self.tree_key(End);
        let end = sel(self);
        self.tree_key(Down);
        check("end", end == "raw/" && sel(self) == end, end.clone());
        // Enter: 폴더는 접거나 펼치고, 문서는 연다. 방향키만으로는 열리지 않는다
        self.tree_enter();
        let opened = self.open_dirs.contains("raw");
        self.tree_enter();
        check("enter-folder", opened && !self.open_dirs.contains("raw"), String::new());
        self.selected = Some(("wiki/index.md".into(), false));
        self.tree_enter();
        check("enter-opens", self.current.as_deref() == Some("wiki/index.md"), format!("{:?}", self.current));
        self.tree_key(Down);
        check("arrow-does-not-open", sel(self) == "wiki/log.md" && self.current.as_deref() == Some("wiki/index.md"), sel(self));
        // 다른 문서를 열면 선택이 따라가고, 선택이 든 폴더를 접으면 그 폴더로 옮겨 간다
        self.navigate(hallasan.clone());
        self.open_ancestors(&hallasan);
        check("open-selects", sel(self) == hallasan, sel(self));
        self.toggle_dir("wiki/places");
        check("collapse-moves-selection", sel(self) == "wiki/places/", sel(self));
        self.toggle_dir("wiki/places");
        // 찾는 중: 맞는 것만 보이고, 폴더는 접히지 않는다
        self.filter = "HALLASAN".into();
        let rows = self.rows();
        let only = rows.iter().filter(|r| !r.is_dir).all(|r| r.path.to_lowercase().contains("hallasan")) && rows.iter().any(|r| r.path == hallasan);
        self.tree_key(Home);
        let top = sel(self);
        let before = self.open_dirs.clone();
        self.tree_key(Left);
        let stayed = sel(self) == top && self.open_dirs == before;
        self.tree_key(Right);
        check("filter", only && stayed && sel(self) != top, format!("{} rows, {top} -> {}", rows.len(), sel(self)));
        self.filter.clear();
        // Delete: 확인 창을 띄우고, 지운 뒤에는 그 자리의 이웃이 선택된다
        self.selected = Some(("wiki/log.md".into(), false));
        self.open_delete("wiki/log.md".into(), false);
        let asked = self.delete_form.is_some() && root.join("wiki/log.md").exists();
        self.confirm_delete();
        check("delete-selects-neighbor", asked && !root.join("wiki/log.md").exists() && sel(self) == "wiki/timeline.md", sel(self));
        // 이름을 바꾼 폴더는 펼친 상태와 선택이 따라온다
        self.open_ancestors(&hallasan);
        self.start_rename(jeju.into(), true, false);
        if let Some(f) = self.name_form.as_mut() {
            f.name = "제주도".into();
        }
        self.apply_name_form();
        let new = "wiki/places/제주도";
        check("rename-keeps-open-and-selection", sel(self) == format!("{new}/") && self.open_dirs.contains(new) && !self.open_dirs.contains(jeju), sel(self));

        if let Ok(p) = std::env::var("MDEDIT_REPORT") {
            let _ = std::fs::write(p, out.join("\n") + "\n");
        }
    }

    /// 목록 우클릭 동작(새 폴더, 폴더 지정 새 문서, 이름 바꾸기, 휴지통 삭제)을 실제로 돌려 본다.
    /// 지운 시험 파일은 실제 휴지통으로 간다.
    fn run_tree_flows(&mut self) {
        let mut out = Vec::new();
        let mut check = |name: &str, ok: bool, detail: String| out.push(format!("{} {name}: {detail}", if ok { "OK  " } else { "FAIL" }));
        let root = self.root.clone();
        let has_dir = |v: &Viewer, p: &str| v.folder_choices().iter().any(|f| f == p);
        let name_it = |v: &mut Viewer, name: &str| {
            if let Some(f) = v.name_form.as_mut() {
                f.name = name.into();
            }
            v.apply_name_form();
        };

        // 1) 새 폴더: 탐색기처럼 '새 폴더'를 바로 만들고 제자리에서 이름을 고친다. 비어 있어도 목록에 보인다
        self.tree_command(TreeCmd::NewFolder("wiki/places".into()));
        check(
            "new-folder-created",
            root.join("wiki/places/새 폴더").is_dir()
                && has_dir(self, "wiki/places/새 폴더")
                && self.name_form.as_ref().is_some_and(|f| f.target == "wiki/places/새 폴더" && f.name == "새 폴더" && f.is_dir && f.created),
            String::new(),
        );
        name_it(self, "새 장소");
        check(
            "new-folder",
            root.join("wiki/places/새 장소").is_dir() && !root.join("wiki/places/새 폴더").exists() && self.name_form.is_none() && has_dir(self, "wiki/places/새 장소"),
            format!("{:?}", self.notice),
        );
        // 같은 이름으로는 바꾸지 못하고 입력 칸이 남는다
        self.tree_command(TreeCmd::NewFolder("wiki/places".into()));
        name_it(self, "새 장소");
        check("new-folder-dup", self.name_form.as_ref().is_some_and(|f| f.error.is_some() && f.focus), String::new());
        let mut bad_ok = true;
        for bad in ["", "a/b", "..", ".x"] {
            name_it(self, bad);
            bad_ok &= self.name_form.as_ref().is_some_and(|f| f.error.is_some());
        }
        check("new-folder-bad-names", bad_ok && !root.join("wiki/places/a").exists(), String::new());
        // 그만두면(Esc) 탐색기처럼 '새 폴더'라는 이름으로 남는다
        self.cancel_name_form();
        check("new-folder-cancel", self.name_form.is_none() && root.join("wiki/places/새 폴더").is_dir(), format!("{:?}", self.notice));
        // 이름을 그대로 두고 확정해도 된다. 또 만들면 번호가 붙는다
        self.tree_command(TreeCmd::NewFolder("wiki/places".into()));
        let second = self.name_form.as_ref().map(|f| f.target.clone()).unwrap_or_default();
        self.apply_name_form();
        check("new-folder-numbered", second == "wiki/places/새 폴더 (2)" && root.join(&second).is_dir() && self.name_form.is_none(), second.clone());
        self.tree_command(TreeCmd::NewFolder(String::new()));
        name_it(self, "자료");
        check("new-folder-root", root.join("자료").is_dir() && has_dir(self, "자료"), String::new());

        // 2) 폴더를 지정한 새 문서
        self.tree_command(TreeCmd::NewDoc("wiki/places/새 장소".into()));
        check("new-doc-folder", self.new_doc.as_ref().is_some_and(|f| f.folder == "wiki/places/새 장소"), String::new());
        if let Some(f) = self.new_doc.as_mut() {
            f.name = "seogwipo".into();
        }
        self.create_doc();
        check("new-doc", root.join("wiki/places/새 장소/seogwipo.md").is_file() && self.current.as_deref() == Some("wiki/places/새 장소/seogwipo.md"), format!("{:?}", self.current));
        self.perform(Action::ExitEdit);
        self.navigate("wiki/places/jeju/hallasan.md".into());

        // 3) 삭제 확인 창: 이 문서를 링크한 문서를 보여 준다. 취소하면 아무 일도 없다
        self.tree_command(TreeCmd::Delete("wiki/places/jeju/aewol.md".into(), false));
        let linked = self.delete_form.as_ref().map(|f| f.linked.clone()).unwrap_or_default();
        check("delete-linked", linked.iter().any(|l| l == "wiki/places/jeju/hallasan.md") && self.delete_form.as_ref().is_some_and(|f| !f.unsaved && f.file_count == 1), format!("{linked:?}"));
        self.delete_form = None;
        check("delete-cancel", root.join("wiki/places/jeju/aewol.md").is_file(), String::new());

        // 4) 이름 바꾸기 (열려 있지 않은 문서). `.md`는 알아서 붙인다
        self.tree_command(TreeCmd::Rename("wiki/places/jeju/aewol.md".into(), false));
        check("rename-prefill", self.name_form.as_ref().is_some_and(|f| f.name == "aewol.md"), String::new());
        name_it(self, "애월");
        check(
            "rename-file",
            root.join("wiki/places/jeju/애월.md").is_file()
                && !root.join("wiki/places/jeju/aewol.md").exists()
                && self.files.iter().any(|f| f == "wiki/places/jeju/애월.md")
                && self.current.as_deref() == Some("wiki/places/jeju/hallasan.md"),
            format!("{:?}", self.notice),
        );
        check("rename-notice-links", self.notice.as_ref().is_some_and(|(m, _)| m.contains("링크한 문서 5개")), format!("{:?}", self.notice));
        self.tree_command(TreeCmd::Rename("wiki/places/jeju/애월.md".into(), false));
        name_it(self, "udo.md");
        check("rename-exists", self.name_form.as_ref().is_some_and(|f| f.error.is_some()) && root.join("wiki/places/jeju/애월.md").is_file(), String::new());
        self.name_form = None;
        check("rename-breaks-link", self.broken.iter().any(|b| b == "wiki/places/jeju/aewol.md"), format!("{:?}", self.broken));

        // 5) 편집 중인 문서의 이름을 바꿔도 쓰던 내용이 남고, 새 이름으로 저장된다
        self.start_edit();
        self.buffer.push_str("\n쓰던 내용");
        self.tree_command(TreeCmd::Rename("wiki/places/jeju/hallasan.md".into(), false));
        name_it(self, "한라산.md");
        check("rename-current", self.current.as_deref() == Some("wiki/places/jeju/한라산.md") && self.is_dirty() && self.buffer.ends_with("쓰던 내용"), format!("{:?}", self.current));
        self.last_poll = std::time::Instant::now() - std::time::Duration::from_secs(5);
        self.poll();
        let saved = self.save(false);
        let text = std::fs::read_to_string(root.join("wiki/places/jeju/한라산.md")).unwrap_or_default();
        check("rename-current-save", saved && !self.conflict && text.contains("쓰던 내용") && !root.join("wiki/places/jeju/hallasan.md").exists(), format!("conflict={}", self.conflict));
        self.perform(Action::ExitEdit);

        // 6) 열린 문서가 든 폴더의 이름을 바꾸면 열린 문서 경로도 따라간다
        self.tree_command(TreeCmd::Rename("wiki/places/jeju".into(), true));
        name_it(self, "제주도");
        let cur = self.current.clone().unwrap_or_default();
        check(
            "rename-folder",
            cur == "wiki/places/제주도/한라산.md" && root.join(&cur).is_file() && !root.join("wiki/places/jeju").exists() && self.history.last() == Some(&cur),
            cur.clone(),
        );

        // 7) 삭제: 열려 있지 않은 문서
        self.tree_command(TreeCmd::Delete("wiki/places/제주도/애월.md".into(), false));
        self.confirm_delete();
        check(
            "delete-file",
            !root.join("wiki/places/제주도/애월.md").exists() && self.delete_form.is_none() && !self.files.iter().any(|f| f.ends_with("애월.md")) && self.current.as_deref() == Some(cur.as_str()),
            format!("{:?}", self.notice),
        );

        // 8) 프로젝트 폴더 밖이나 프로젝트 폴더 자체는 지우지 않는다
        let ext = root.parent().unwrap().join("ext");
        std::fs::create_dir_all(&ext).unwrap();
        std::fs::write(ext.join("keep.txt"), "x").unwrap();
        let mut guard_ok = true;
        for bad in ["../ext/keep.txt", "../ext", "", "."] {
            self.delete_form = Some(DeleteForm { path: bad.into(), is_dir: false, file_count: 1, linked: Vec::new(), unsaved: false, error: None });
            self.confirm_delete();
            guard_ok &= self.delete_form.as_ref().is_some_and(|f| f.error.is_some());
        }
        self.delete_form = None;
        check("delete-guard", guard_ok && ext.join("keep.txt").is_file() && root.join("wiki").is_dir(), String::new());

        // 9) 편집 중인 열린 문서를 지우면 경고하고, 지운 뒤 다른 문서로 넘어간다
        self.start_edit();
        self.buffer.push_str("\n안 저장");
        self.tree_command(TreeCmd::Delete(cur.clone(), false));
        check("delete-current-warns", self.delete_form.as_ref().is_some_and(|f| f.unsaved), String::new());
        self.confirm_delete();
        check("delete-current", !root.join(&cur).exists() && self.current.as_deref() == Some("wiki/index.md") && !self.editing && !self.history.contains(&cur), format!("{:?}", self.current));

        // 10) 폴더 삭제: 안의 파일 수를 세어 보여 주고 통째로 보낸다
        let n = crate::doc::count_files(&root.join("wiki/places/제주도"));
        self.tree_command(TreeCmd::Delete("wiki/places/제주도".into(), true));
        check("delete-folder-count", n >= 3 && self.delete_form.as_ref().is_some_and(|f| f.file_count == n && f.is_dir), format!("{n}"));
        self.confirm_delete();
        check("delete-folder", !root.join("wiki/places/제주도").exists() && !has_dir(self, "wiki/places/제주도") && self.current.as_deref() == Some("wiki/index.md"), String::new());
        self.tree_command(TreeCmd::Delete("자료".into(), true));
        self.confirm_delete();
        check("delete-empty-folder", !root.join("자료").exists() && !has_dir(self, "자료"), String::new());

        if let Ok(report) = std::env::var("MDEDIT_REPORT") {
            let _ = std::fs::write(report, out.join("\n") + "\n");
        }
    }

    /// 이미지 넣기(안·밖, 복사·그대로, 설정)와 크기 변경을 실제로 돌려 본다.
    /// 프로젝트 복사본 옆에 ext/outside.png, ext2/outside.png(내용 다름)가 있어야 한다.
    fn run_image_flows(&mut self) {
        let mut out = Vec::new();
        let mut check = |name: &str, ok: bool, detail: String| out.push(format!("{} {name}: {detail}", if ok { "OK  " } else { "FAIL" }));
        let base = self.root.parent().unwrap().to_path_buf();
        let (ext, ext2) = (base.join("ext/outside.png"), base.join("ext2/outside.png"));
        let ext_plain = crate::doc::plain_path(&ext);
        let dir = self.root.join("wiki/places/jeju");
        let last = |v: &Viewer| v.buffer.trim_end().lines().last().unwrap_or("").to_string();

        // 1) 보기 모드에서는 넣지 않는다
        let before = self.source.clone();
        self.insert_images(vec![ext.clone()]);
        check("view-mode", !self.editing && self.image_form.is_none() && self.source == before, format!("{:?}", self.notice));

        // 2) 프로젝트 안의 이미지는 묻지 않고 상대 경로로
        self.start_edit();
        self.cursor = None;
        self.insert_images(vec![self.root.join("wiki/tips/지도 그림.png")]);
        check("inside", self.image_form.is_none() && last(self) == "![지도 그림](<../../tips/지도 그림.png>)", last(self));

        // 2-1) svg와 bmp도 이미지로 넣는다
        for name in ["도형.svg", "점.bmp"] {
            let p = self.root.join("wiki/tips").join(name);
            self.insert_images(vec![p.clone()]);
            let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
            check(&format!("inside-{name}"), crate::doc::is_image(&p) && self.image_form.is_none() && last(self) == format!("![{stem}](../../tips/{name})"), last(self));
        }

        // 3) 밖의 이미지는 묻는다. 답하기 전에는 아무것도 하지 않는다
        let before = self.buffer.clone();
        self.insert_images(vec![ext.clone()]);
        check("ask", self.image_form.is_some() && self.buffer == before && !dir.join("images").exists(), String::new());
        check("ask-folder", self.image_form.as_ref().is_some_and(|f| f.folder == "wiki/places/jeju/images"), String::new());

        // 4) 복사해서 넣기
        self.answer_image_form(true);
        check("copy", dir.join("images/outside.png").is_file() && last(self) == "![outside](images/outside.png)", last(self));
        check("copy-keeps-source", ext.is_file() && self.outside_image == OutsideImage::Ask, String::new());

        // 5) 같은 파일을 또 넣으면 다시 복사하지 않는다
        self.insert_images(vec![ext.clone()]);
        self.answer_image_form(true);
        check("no-duplicate", !dir.join("images/outside (2).png").exists() && last(self) == "![outside](images/outside.png)", last(self));

        // 6) 이름만 같고 내용이 다르면 번호를 붙인다 (덮어쓰지 않는다)
        self.insert_images(vec![ext2.clone()]);
        self.answer_image_form(true);
        check(
            "numbered",
            dir.join("images/outside (2).png").is_file()
                && last(self) == "![outside](<images/outside (2).png>)"
                && std::fs::read(dir.join("images/outside.png")).ok() == std::fs::read(&ext).ok(),
            last(self),
        );

        // 7) 원래 경로 그대로 넣기
        let count = std::fs::read_dir(dir.join("images")).unwrap().count();
        self.insert_images(vec![ext.clone()]);
        self.answer_image_form(false);
        check("keep", last(self) == format!("![outside]({ext_plain})") && std::fs::read_dir(dir.join("images")).unwrap().count() == count, last(self));

        // 8) 복사할 폴더가 잘못되면 창을 닫지 않고 알려 준다
        let before = self.buffer.clone();
        self.insert_images(vec![ext.clone()]);
        if let Some(f) = self.image_form.as_mut() {
            f.folder = "../밖".into();
        }
        self.answer_image_form(true);
        check("bad-folder", self.image_form.as_ref().is_some_and(|f| f.error.is_some()) && self.buffer == before && !base.join("밖").exists(), String::new());
        self.image_form = None;

        // 9) '다음부터 묻지 않기'를 고르면 설정에 남고, 다음부터 묻지 않는다
        self.insert_images(vec![ext.clone()]);
        if let Some(f) = self.image_form.as_mut() {
            f.remember = true;
        }
        self.answer_image_form(false);
        check("remember", self.outside_image == OutsideImage::Keep, format!("{:?}", self.outside_image));
        self.buffer.push_str("\n끝");
        self.insert_images(vec![ext.clone()]);
        check("keep-no-ask", self.image_form.is_none() && last(self) == format!("![outside]({ext_plain})"), last(self));

        // 10) 설정: 항상 복사 + 폴더 이름
        self.outside_image = OutsideImage::Copy;
        self.image_folder = "그림/사진".into();
        self.insert_images(vec![ext.clone()]);
        check(
            "copy-no-ask",
            self.image_form.is_none() && dir.join("그림/사진/outside.png").is_file() && last(self) == "![outside](그림/사진/outside.png)",
            last(self),
        );

        // 11) 여러 장을 줄 중간에 넣으면 한 장씩 줄을 따로 잡는다
        self.buffer = "앞뒤".into();
        self.cursor = Some((1, 1));
        self.insert_images(vec![ext.clone(), self.root.join("wiki/tips/지도 그림.png")]);
        check(
            "block",
            self.buffer == "앞\n![outside](그림/사진/outside.png)\n\n![지도 그림](<../../tips/지도 그림.png>)\n뒤",
            format!("{:?}", self.buffer),
        );

        // 12) 크기 바꾸기: 프론트매터가 있어도 맞는 줄을 고친다
        self.buffer = "---\ntype: x\n---\n# 제목\n\n![사진](images/outside.png)\n\n끝\n".into();
        let text = self.buffer.clone();
        self.render_text(&text);
        let line = self.segments.iter().find_map(|s| match s {
            crate::doc::Segment::Image(i) => Some(i.line),
            _ => None,
        });
        if let Some(line) = line {
            self.apply_resize(line, Some((150, None)));
        }
        check("resize", self.buffer.contains("\n<img src=\"images/outside.png\" alt=\"사진\" width=\"150\">\n") && self.buffer.starts_with("---\ntype: x\n---\n# 제목\n"), format!("{line:?}"));
        if let Some(line) = line {
            self.apply_resize(line, None);
        }
        check("resize-reset", self.buffer == text, String::new());
        // 가로·세로를 따로 정하면 `height`도 적는다
        if let Some(line) = line {
            self.apply_resize(line, Some((300, Some(80))));
        }
        check("resize-free", self.buffer.contains("\n<img src=\"images/outside.png\" alt=\"사진\" width=\"300\" height=\"80\">\n"), String::new());
        let text2 = self.buffer.clone();
        self.render_text(&text2);
        let size = self.segments.iter().find_map(|s| match s {
            crate::doc::Segment::Image(i) => Some(i.size),
            _ => None,
        });
        check("resize-free-read", size == Some(Some((300, Some(80)))), format!("{size:?}"));

        if let Ok(report) = std::env::var("MDEDIT_REPORT") {
            let _ = std::fs::write(report, out.join("\n") + "\n");
        }
    }

    /// 저장·링크·새 문서·가져오기·충돌 감지를 실제로 돌려 보고 MDEDIT_REPORT 파일에 결과를 적는다.
    /// 반드시 프로젝트 복사본을 열고 돌릴 것 (파일을 실제로 바꾼다).
    fn run_flows(&mut self) {
        let mut out = Vec::new();
        let mut check = |name: &str, ok: bool, detail: String| out.push(format!("{} {name}: {detail}", if ok { "OK  " } else { "FAIL" }));
        let cur = self.current.clone().unwrap_or_default();
        let full = self.root.join(&cur);

        // 1) 링크 넣기: 문서 끝에 `[[`를 친 것처럼
        self.start_edit();
        self.buffer.push_str("\n[[");
        let n = self.buffer.chars().count();
        self.open_picker((n - 2, n), false);
        self.insert_link("wiki/places/jeju/aewol.md");
        check("link", self.buffer.ends_with("\n[애월](aewol.md)"), format!("{:?}", self.buffer.lines().last()));
        check("cursor", self.set_cursor == Some(self.buffer.chars().count()), format!("{:?}", self.set_cursor));

        // 2) 선택한 글자를 링크 이름으로
        self.buffer.push_str("\n계획");
        let n = self.buffer.chars().count();
        self.open_picker((n - 2, n), true);
        self.insert_link("wiki/plans/jeju.md");
        check("link-label", self.buffer.ends_with("\n[계획](../../plans/jeju.md)"), format!("{:?}", self.buffer.lines().last()));

        // 3) 저장: 디스크에 쓰이고, 원래 줄바꿈 형식이 유지되는가
        let was_crlf = self.crlf;
        check("dirty", self.is_dirty(), String::new());
        let saved = self.save(false);
        let disk = std::fs::read_to_string(&full).unwrap_or_default();
        check("save", saved && !self.is_dirty() && disk.contains("[애월](aewol.md)"), format!("saved={saved}"));
        check("newline", disk.contains("\r\n") == was_crlf, format!("crlf={was_crlf}"));
        check("no-temp", !full.with_file_name(".hallasan.md.mdedit~").exists(), String::new());

        // 4) 충돌: 편집 중 밖에서 바뀌면 덮어쓰지 않는다
        self.buffer.push_str("\n내 변경");
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(&full, "밖에서 바꿈\n").unwrap();
        self.last_poll = std::time::Instant::now() - std::time::Duration::from_secs(5);
        self.poll();
        check("conflict", self.conflict && self.buffer.ends_with("내 변경"), format!("conflict={}", self.conflict));
        let blocked = !self.save(false);
        check("conflict-blocks-save", blocked && std::fs::read_to_string(&full).unwrap() == "밖에서 바꿈\n", String::new());
        let forced = self.save(true);
        check("overwrite", forced && !self.conflict && std::fs::read_to_string(&full).unwrap().contains("내 변경"), String::new());

        // 5) 편집 중이 아닐 때 밖에서 바뀌면 조용히 다시 읽는다
        self.perform(Action::ExitEdit);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(&full, "# 다시 읽기\n").unwrap();
        self.last_poll = std::time::Instant::now() - std::time::Duration::from_secs(5);
        self.poll();
        check("reload", self.source == "# 다시 읽기\n" && !self.conflict, String::new());

        // 6) 새 문서: 템플릿 복사 + 날짜 채움, 편집 모드로 열림, 덮어쓰기 금지
        self.open_new_doc("wiki/places", "seogwipo", None);
        self.create_doc();
        let seogwipo = self.root.join("wiki/places/seogwipo.md");
        let text = std::fs::read_to_string(&seogwipo).unwrap_or_default();
        check("new-doc", self.current.as_deref() == Some("wiki/places/seogwipo.md") && self.editing, format!("{:?} editing={}", self.current, self.editing));
        check("template", text.contains("## 한 줄 요약") && text.contains(&format!("updated: {}", crate::doc::today())), String::new());
        self.open_new_doc("wiki/places", "seogwipo.md", None);
        self.create_doc();
        check("no-overwrite", self.new_doc.as_ref().is_some_and(|f| f.error.is_some()), format!("{:?}", self.new_doc.as_ref().and_then(|f| f.error.clone())));
        self.new_doc = None;
        self.open_new_doc("../밖", "x", None);
        self.create_doc();
        check("no-escape", self.new_doc.as_ref().is_some_and(|f| f.error.is_some()) && !self.root.parent().unwrap().join("밖").exists(), String::new());
        self.new_doc = None;

        // 7) 저장 안 된 변경이 있으면 이동 전에 묻는다
        self.buffer.push_str("\n안 저장");
        self.request(Action::Navigate("wiki/index.md".into()));
        check("confirm", self.confirm.is_some() && self.current.as_deref() == Some("wiki/places/seogwipo.md"), String::new());
        self.confirm = None;
        self.buffer = self.source.clone();

        // 8) 가져오기: 밖의 파일을 raw/로 복사, 같은 이름은 번호를 붙인다
        let ext = self.root.parent().unwrap().join("ext");
        std::fs::create_dir_all(&ext).unwrap();
        std::fs::write(ext.join("메모.md"), "# 가져온 메모\n").unwrap();
        for _ in 0..2 {
            self.import = Some(ImportForm { sources: vec![ext.join("메모.md")], folder: "raw".into(), error: None });
            self.do_import();
        }
        check("import", self.root.join("raw/메모.md").is_file() && self.root.join("raw/메모 (2).md").is_file(), format!("{:?}", self.notice));
        check("import-open", self.current.as_deref() == Some("raw/메모 (2).md"), format!("{:?}", self.current));
        check("import-keeps-source", ext.join("메모.md").is_file(), String::new());

        // 9) 새로 만든 문서도 링크 찾기 목록에 제목으로 나온다
        check("titles", self.titles.get("raw/메모.md").map(String::as_str) == Some("가져온 메모"), String::new());

        if let Ok(report) = std::env::var("MDEDIT_REPORT") {
            let _ = std::fs::write(report, out.join("\n") + "\n");
        }
    }

    /// 폴더 닫기와 다시 열기를 돌려 본다. 파일은 바꾸지 않는다.
    fn run_close_flows(&mut self) {
        let mut out = Vec::new();
        let mut check = |name: &str, ok: bool, detail: String| out.push(format!("{} {name}: {detail}", if ok { "OK  " } else { "FAIL" }));
        let root = self.root.clone();
        let cur = self.current.clone().unwrap_or_default();
        let open_before = self.open_dirs.clone();
        let disk = std::fs::read_to_string(root.join(&cur)).unwrap_or_default();

        check("start", !self.closed && !cur.is_empty() && !self.files.is_empty(), cur.clone());
        // 1) 변경이 없으면 바로 닫힌다
        self.request(Action::CloseFolder);
        check("close", self.closed && self.files.is_empty() && self.current.is_none() && self.confirm.is_none() && !self.editing, format!("{:?}", self.current));
        check("close-keeps-root", self.root == root && self.open_dirs == open_before, String::new());
        // 2) 닫힌 상태에서 없는 것을 열려 하면 그대로 닫혀 있고 알려 준다
        self.open_target(&root.join("없는 폴더"));
        check("open-missing", self.closed && self.notice.as_ref().is_some_and(|(_, e)| *e), format!("{:?}", self.notice));
        // 3) 같은 폴더를 다시 열면 펼쳐 둔 폴더가 그대로다
        self.open_target(&root);
        check("reopen", !self.closed && !self.files.is_empty() && self.current.is_some() && self.open_dirs == open_before, format!("{:?}", self.current));
        // 4) 파일로 열면 그 문서가 열린다
        self.close_folder();
        self.open_target(&root.join(&cur));
        check("reopen-file", !self.closed && self.current.as_deref() == Some(cur.as_str()), format!("{:?}", self.current));
        // 5) 저장하지 않은 변경이 있으면 묻고, 답하기 전에는 닫지 않는다
        self.start_edit();
        self.buffer.push_str("\n안 저장");
        self.request(Action::CloseFolder);
        check("close-asks", self.confirm.is_some() && !self.closed && self.editing, String::new());
        // '저장 안 함'을 고른 것처럼
        self.confirm = None;
        self.buffer = self.source.clone();
        self.perform(Action::CloseFolder);
        check("close-discard", self.closed && std::fs::read_to_string(root.join(&cur)).unwrap_or_default() == disk, String::new());

        if let Ok(p) = std::env::var("MDEDIT_REPORT") {
            let _ = std::fs::write(p, out.join("\n") + "\n");
        }
    }

    /// 찾기·바꾸기와 폴더 전체 찾기를 돌려 본다.
    fn run_find_flows(&mut self) {
        let mut out = Vec::new();
        let mut check = |name: &str, ok: bool, detail: String| out.push(format!("{} {name}: {detail}", if ok { "OK  " } else { "FAIL" }));
        let cur = self.current.clone().unwrap_or_default();
        let word = "한라산";

        // 1) 보기 모드: 화면에 보이는 글에서 찾고 첫 곳을 가리킨다
        self.open_find(false);
        self.find.query = word.into();
        self.find_sync();
        let seen = self.find.shown.len();
        check("view-find", seen > 0 && self.find.active == Some(0), format!("{seen} {:?}", self.find.active));
        // 다음·이전은 끝에서 돌아온다
        self.find_step(-1);
        check("view-prev-wraps", self.find.active == Some(seen - 1), format!("{:?}", self.find.active));
        self.find_step(1);
        check("view-next-wraps", self.find.active == Some(0), format!("{:?}", self.find.active));
        self.find.query = "없는 낱말 zzz".into();
        self.find_sync();
        check("view-none", self.find.shown.is_empty() && self.find.active.is_none(), String::new());

        // 2) 편집 모드: 원문에서 찾는다. 대소문자 구분은 옵션이다
        self.start_edit();
        self.buffer = "Alpha beta\nalpha Beta 한라산\n한라산 ALPHA\n".into();
        self.cursor = Some((0, 0));
        self.find.query = "alpha".into();
        self.find_sync();
        check("edit-find", self.find.matches == [(0, 5), (11, 16), (30, 35)] && self.find.active == Some(0), format!("{:?}", self.find.matches));
        self.find.case = true;
        self.find_sync();
        check("edit-case", self.find.matches == [(11, 16)], format!("{:?}", self.find.matches));
        // 옵션을 바꿔 다시 찾아도 가리키던 곳을 그대로 가리킨다
        self.find.case = false;
        self.find_sync();
        check("edit-keeps-place", self.find.active == Some(1), format!("{:?}", self.find.active));
        self.find_step(1);
        check("edit-next", self.find.active == Some(2) && self.find.select == Some((30, 35)), format!("{:?} {:?}", self.find.active, self.find.select));
        self.find_step(1);
        check("edit-wraps", self.find.active == Some(0), format!("{:?}", self.find.active));
        self.find_step(1);

        // 3) 바꾸기: 가리키는 곳 하나만 바꾸고 다음 곳으로 간다
        self.find.with = "가".into();
        self.find_replace_one();
        self.find_sync();
        check(
            "replace-one",
            self.buffer == "Alpha beta\n가 Beta 한라산\n한라산 ALPHA\n" && self.find.matches.len() == 2 && self.find.active == Some(1),
            format!("{:?} {:?}", self.buffer, self.find.active),
        );
        // 모두 바꾸기
        self.find.query = word.into();
        self.find.with = "산".into();
        self.find_sync();
        self.find_replace_all();
        self.find_sync();
        check("replace-all", self.buffer == "Alpha beta\n가 Beta 산\n산 ALPHA\n" && self.find.matches.is_empty(), format!("{:?}", self.buffer));
        // 보기 모드에서 바꾸기를 열면 편집 모드로 넘어간다
        self.buffer = self.source.clone();
        self.perform(Action::ExitEdit);
        self.open_find(true);
        check("replace-enters-edit", self.editing && self.find.replace, String::new());
        self.perform(Action::ExitEdit);

        // 4) 폴더 전체: 문서마다 직접 센 개수와 같아야 한다
        let mut want = 0;
        let mut docs = 0;
        for f in &self.files {
            let n = std::fs::read_to_string(self.root.join(f)).unwrap_or_default().matches(word).count();
            want += n;
            docs += usize::from(n > 0);
        }
        self.find.query = word.into();
        self.find.folder = true;
        self.find_in_folder();
        let got_docs = self.find.rows.iter().filter(|r| matches!(r, crate::HitRow::File(..))).count();
        check("folder-find", self.find.hits_open && self.find.hits.len() == want && got_docs == docs && want > 0, format!("{} / {want}, 문서 {got_docs} / {docs}", self.find.hits.len()));
        // 결과를 열면 그 문서로 가고 찾은 줄을 가리킨다
        let last = self.find.hits.len() - 1;
        let hit = self.find.hits[last].clone();
        self.open_hit(last);
        self.find_sync();
        let at = self.find.active.and_then(|a| self.find.shown.get(a)).map(|m| m.2);
        check(
            "folder-open",
            self.current.as_deref() == Some(hit.path.as_str()) && hit.path != cur && at.is_some_and(|l| l >= hit.line),
            format!("{:?} 줄 {:?} / {}", self.current, at, hit.line),
        );
        // 편집 모드에서는 찾은 글자 위치를 그대로 가리킨다
        self.start_edit();
        self.open_hit(last);
        self.find_sync();
        let at = self.find.active.and_then(|a| self.find.matches.get(a)).map(|m| m.0);
        check("folder-open-edit", at == Some(hit.offset), format!("{at:?} / {}", hit.offset));
        self.perform(Action::ExitEdit);
        // 찾기 줄을 닫으면 강조가 사라지고 결과 칸은 남는다
        self.close_find();
        self.find_sync();
        check("close", !self.find.open && self.find.shown.is_empty() && self.find.hits_open, String::new());
        self.find.query = "없는 낱말 zzz".into();
        self.find_in_folder();
        check("folder-none", self.find.hits.is_empty() && self.find.hits_open, String::new());

        if let Ok(p) = std::env::var("MDEDIT_REPORT") {
            let _ = std::fs::write(p, out.join("\n") + "\n");
        }
    }

    /// 찾기·바꾸기를 실제 키 입력과 같은 이벤트로 돌려 본다 (MDEDIT_STATE=findkeys).
    /// 한 단계에 키 하나씩 넣고, 다음 단계에서 그 결과를 본다.
    fn find_key_script(&mut self, raw: &mut egui::RawInput) {
        use egui::{Event, ImeEvent, Key, Modifiers};
        static OUT: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        static LAST: AtomicU32 = AtomicU32::new(0);
        let frame = FRAME.load(Ordering::Relaxed);
        if frame < 8 {
            return;
        }
        raw.focused = true;
        if (frame - 8) % 4 != 0 {
            return;
        }
        let key = |key, modifiers| Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers };
        let ctrl = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
        let text = |t: &str| Event::Text(t.into());
        let pre = |t: &str| Event::Ime(ImeEvent::Preedit { text: t.into(), active_range_chars: None });
        let commit = |t: &str| Event::Ime(ImeEvent::Commit(t.into()));
        let check = |name: &str, ok: bool, detail: String| OUT.lock().unwrap().push(format!("{} {name}: {detail}", if ok { "OK  " } else { "FAIL" }));
        let active = self.find.active.map_or(99, |a| a as u32);
        match (frame - 8) / 4 {
            0 => {
                self.buffer = "alpha beta\nAlpha 한글 한글\nalpha\n".into();
                self.set_cursor = Some(0);
            }
            // 편집 모드: Ctrl+H → 검색어 → Tab → 바꿀 내용 → Enter 두 번
            1 => raw.events.push(key(Key::H, ctrl)),
            2 => {
                check("ctrl-h-opens", self.find.open && self.find.replace, String::new());
                raw.events.push(text("alpha"));
            }
            3 => {
                check("typed-query", self.find.query == "alpha" && self.find.matches.len() == 3 && self.find.active == Some(0), format!("{:?} {:?}", self.find.query, self.find.matches));
                raw.events.push(key(Key::Tab, Modifiers::NONE));
            }
            4 => raw.events.push(text("zz")),
            5 => {
                check("tab-to-replace", self.find.with == "zz" && self.find.query == "alpha", format!("{:?} {:?}", self.find.query, self.find.with));
                raw.events.push(key(Key::Enter, Modifiers::NONE));
            }
            6 => raw.events.push(key(Key::Enter, Modifiers::NONE)),
            7 => {
                check("enter-replaces", self.buffer == "zz beta\nzz 한글 한글\nalpha\n" && self.find.matches.len() == 1, format!("{:?}", self.buffer));
                raw.events.push(key(Key::Escape, Modifiers::NONE));
            }
            // Ctrl+F로 다시 열면 지난 검색어가 선택돼 있어 바로 덮어쓴다. 한글은 조합해서 넣는다.
            8 => {
                check("esc-closes", !self.find.open, String::new());
                raw.events.push(key(Key::F, ctrl));
            }
            9 => raw.events.push(pre("한")),
            10 => raw.events.extend([commit("한"), pre("글")]),
            11 => raw.events.extend([commit("글"), key(Key::Enter, Modifiers::NONE)]),
            12 => {
                check("hangul-query", self.find.query == "한글" && self.find.matches.len() == 2, format!("{:?} {:?}", self.find.query, self.find.matches));
                LAST.store(active, Ordering::Relaxed);
                raw.events.push(key(Key::F3, Modifiers::NONE));
            }
            13 => {
                let before = LAST.swap(active, Ordering::Relaxed);
                check("f3-next", active < 2 && active != before, format!("{before} -> {active}"));
                raw.events.push(key(Key::F3, Modifiers::SHIFT));
            }
            14 => {
                let before = LAST.load(Ordering::Relaxed);
                check("shift-f3-prev", active < 2 && active != before, format!("{before} -> {active}"));
                raw.events.push(key(Key::H, ctrl));
            }
            // `바꾸기` 버튼을 마우스로 누른다. 글이 바뀐 바로 그 프레임에도 미리보기가 그려져야 한다.
            15 => {
                if let Some(r) = self.find.replace_rect {
                    let pos = r.center();
                    raw.events.extend([Event::PointerMoved(pos), Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }]);
                }
            }
            16 => {
                if let Some(r) = self.find.replace_rect {
                    raw.events.push(Event::PointerButton { pos: r.center(), button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
                }
            }
            17 => {
                check("button-replaces", self.buffer.matches("한글").count() == 1 && self.buffer.matches("zz").count() == 3, format!("{:?}", self.buffer));
                raw.events.push(key(Key::Escape, Modifiers::NONE));
            }
            // 찾기 칸에서 한글을 조합하던 중에 Tab: 글자는 찾기 칸에 확정되고 바꾸기 칸은 그대로여야 한다
            18 => raw.events.push(key(Key::H, ctrl)),
            19 => raw.events.push(pre("글")),
            20 => raw.events.extend([commit("글"), key(Key::Tab, Modifiers::NONE)]),
            21 => raw.events.push(text("q")),
            22 => {
                check("tab-while-composing", self.find.query == "글" && self.find.with.replace('q', "") == "zz" && self.find.with.contains('q'), format!("{:?} {:?}", self.find.query, self.find.with));
                raw.events.push(key(Key::Escape, Modifiers::NONE));
            }
            // 보기 모드: Ctrl+Shift+F → 검색어 → Enter → 아래 방향키로 결과 칸 → Enter로 열기 → Esc 두 번
            23 => {
                self.buffer = self.source.clone();
                self.perform(Action::ExitEdit);
                raw.events.push(key(Key::F, Modifiers { shift: true, ..ctrl }));
            }
            24 => {
                check("ctrl-shift-f", self.find.open && self.find.folder && !self.editing, String::new());
                raw.events.push(text("한라산"));
            }
            25 => raw.events.push(key(Key::Enter, Modifiers::NONE)),
            26 => {
                check("folder-enter", self.find.hits_open && self.find.hits_query == "한라산" && self.find.hits.len() > 2, format!("{:?} {}", self.find.query, self.find.hits.len()));
                raw.events.push(key(Key::ArrowDown, Modifiers::NONE));
            }
            27 => {
                check("down-to-results", self.find.hits_focus && self.find.hits_sel == 0, String::new());
                raw.events.push(key(Key::ArrowDown, Modifiers::NONE));
            }
            28 => {
                check("down-moves", self.find.hits_sel == 1, format!("{}", self.find.hits_sel));
                raw.events.push(key(Key::Enter, Modifiers::NONE));
            }
            29 => {
                let want = self.find.hits.get(1).map(|h| h.path.clone());
                check("enter-opens-hit", want.is_some() && self.current == want, format!("{:?}", self.current));
                raw.events.push(key(Key::Escape, Modifiers::NONE));
            }
            30 => {
                check("esc-closes-results", !self.find.hits_open && self.find.open, String::new());
                raw.events.push(key(Key::Escape, Modifiers::NONE));
            }
            31 => {
                check("esc-closes-find", !self.find.open, String::new());
                if let Ok(p) = std::env::var("MDEDIT_REPORT") {
                    let _ = std::fs::write(p, OUT.lock().unwrap().join("\n") + "\n");
                }
            }
            _ => {}
        }
    }

    /// 편집 칸의 커서 줄을 미리보기가 따라가는지 본다 (MDEDIT_STATE=follow).
    /// 블록 종류마다 커서를 옮기고, 그 줄에 해당하는 미리보기 범위가 화면 안에 들어왔는지 본다.
    fn follow_script(&mut self, raw: &mut egui::RawInput) {
        static OUT: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        // 지난 단계에 커서를 둔 곳: (이름, 줄, 본문 맨 위부터 잰 미리보기 위치)
        static SEEN: std::sync::Mutex<Vec<(&str, usize, f32)>> = std::sync::Mutex::new(Vec::new());
        static KEPT: AtomicU32 = AtomicU32::new(0);
        const LONG: &str = "wiki/reference/formatting.md";
        // 멀리 오가도록 순서를 섞었다: (이름, 그 줄에 있는 글)
        const PROBES: [(&str, &str); 8] = [
            ("image", "<img src="),
            ("title", "# 서식 모음"),
            ("code", "println!"),
            ("paragraph", "문단을 나누지 않고"),
            ("table", "| 세로 | 200 |"),
            ("list", "- [x] 끝낸 일"),
            ("pending", "> 미정:"),
            ("heading", "## 글자"),
        ];
        let frame = FRAME.load(Ordering::Relaxed);
        if frame < 8 {
            return;
        }
        raw.focused = true;
        // 스크롤은 여러 프레임에 걸쳐 움직이므로 단계 사이를 넉넉히 둔다
        if (frame - 8) % 30 != 0 {
            return;
        }
        let check = |name: &str, ok: bool, detail: String| OUT.lock().unwrap().push(format!("{} {name}: {detail}", if ok { "OK  " } else { "FAIL" }));
        let step = ((frame - 8) / 30) as usize;
        // 커서를 `pat`이 있는 줄의 처음으로 옮긴다. 돌려주는 값은 그 줄 번호.
        let goto = |v: &mut Viewer, pat: &str| -> usize {
            let at = v.buffer.find(pat).map_or(0, |b| v.buffer[..b].rfind('\n').map_or(0, |n| n + 1));
            v.set_cursor = Some(v.buffer[..at].chars().count());
            v.buffer[..at].matches('\n').count()
        };
        let visible = |v: &Viewer| v.follow_view.is_some_and(|f| f[0] >= f[2] - 1.0 && f[1] <= f[3] + 1.0);
        match step {
            0 => {
                self.follow_cursor = true;
                self.show_doc(LONG.into());
                self.start_edit();
            }
            // 편집 모드에 들어가면 커서가 글 끝에 있어도 미리보기는 맨 위에 그대로 있다
            1 => {
                check("no-jump-on-open", self.pane_scroll[1] == 0.0, format!("{:?} {:?}", self.pane_scroll, self.follow_line));
                let line = goto(self, PROBES[0].1);
                SEEN.lock().unwrap().push((PROBES[0].0, line, 0.0));
            }
            n if n <= PROBES.len() + 1 => {
                // 지난 단계에 옮긴 커서를 미리보기가 따라왔는가
                let (name, line) = SEEN.lock().unwrap().last().map(|s| (s.0, s.1)).unwrap();
                let view = self.follow_view;
                check(&format!("follows-{name}"), self.follow_line == Some(line) && visible(self), format!("line={line} view={view:?} scroll={}", self.pane_scroll[1]));
                if let (Some(v), Some(last)) = (view, SEEN.lock().unwrap().last_mut()) {
                    last.2 = v[0];
                }
                if let Some(p) = PROBES.get(n - 1) {
                    let line = goto(self, p.1);
                    SEEN.lock().unwrap().push((p.0, line, 0.0));
                } else {
                    // 다 돌았다. 줄 순서와 미리보기 위치 순서가 같은가 (엉뚱한 블록을 가리키지 않는가)
                    let mut seen = SEEN.lock().unwrap().clone();
                    seen.sort_by_key(|s| s.1);
                    let ordered = seen.len() == PROBES.len() && seen.windows(2).all(|w| w[0].2 < w[1].2);
                    check("order", ordered, format!("{seen:?}"));
                    // 머리말 줄에 커서를 두면 맨 위로
                    self.set_cursor = Some(0);
                }
            }
            n if n == PROBES.len() + 2 => {
                check("frontmatter-top", self.pane_scroll[1] == 0.0, format!("{:?}", self.pane_scroll));
                // 켜 둔 채로 아래로 보낸 뒤
                goto(self, PROBES[0].1);
            }
            n if n == PROBES.len() + 3 => {
                check("moved-down", self.pane_scroll[1] > 1.0, format!("{:?}", self.pane_scroll));
                KEPT.store(self.pane_scroll[1].to_bits(), Ordering::Relaxed);
                // 끄고 커서를 위로 옮기면 미리보기는 그대로 있다
                self.follow_cursor = false;
                goto(self, PROBES[1].1);
            }
            n if n == PROBES.len() + 4 => {
                let kept = f32::from_bits(KEPT.load(Ordering::Relaxed));
                check("off-stays", self.follow_view.is_none() && self.pane_scroll[1] == kept, format!("{:?} {kept}", self.pane_scroll));
                // 다시 켜고 커서를 옮기면 따라온다
                self.follow_cursor = true;
                goto(self, PROBES[7].1);
            }
            n if n == PROBES.len() + 5 => {
                check("on-again", visible(self), format!("{:?}", self.follow_view));
                if let Ok(p) = std::env::var("MDEDIT_REPORT") {
                    let _ = std::fs::write(p, OUT.lock().unwrap().join("\n") + "\n");
                }
            }
            _ => {}
        }
    }

    /// 문서를 열면 편집 칸과 미리보기가 맨 위에서 시작하는지 본다 (MDEDIT_STATE=scrolltop).
    /// 휠 이벤트로 두 칸을 내린 뒤 문서를 열어 본다. 같은 문서에서 보기와 편집을 오갈 때는 위치가 남아야 한다.
    fn scroll_script(&mut self, raw: &mut egui::RawInput) {
        static OUT: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        const LONG: &str = "wiki/reference/formatting.md";
        const SHORT: &str = "wiki/places/jeju/hallasan.md";
        let frame = FRAME.load(Ordering::Relaxed);
        if frame < 8 {
            return;
        }
        raw.focused = true;
        // 휠 스크롤은 여러 프레임에 걸쳐 움직이므로 단계 사이를 넉넉히 둔다
        if (frame - 8) % 30 != 0 {
            return;
        }
        let check = |name: &str, ok: bool, detail: String| OUT.lock().unwrap().push(format!("{} {name}: {detail}", if ok { "OK  " } else { "FAIL" }));
        // 창 왼쪽 3분의 1 지점은 편집 칸, 오른쪽 끝 가까이는 미리보기다
        let width = raw.screen_rect.map_or(1400.0, |r| r.width());
        let mut wheel = |x: f32| {
            raw.events.push(egui::Event::PointerMoved(egui::pos2(x, 400.0)));
            raw.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -120.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            });
        };
        let y = self.pane_scroll;
        match (frame - 8) / 30 {
            0 => {
                self.show_doc(LONG.into());
                self.start_edit();
            }
            1 => wheel(width - 200.0),
            2 => wheel(width / 3.0),
            // 보기 모드에서 다른 문서를 거쳐 돌아와 편집 모드에 들어간다
            3 => {
                check("scrolled", y[0] > 1.0 && y[1] > 1.0, format!("{y:?}"));
                self.editing = false;
                self.show_doc(SHORT.into());
            }
            4 => {
                self.show_doc(LONG.into());
                self.start_edit();
            }
            5 => {
                check("top-after-reopen", self.editing && y == [0.0, 0.0], format!("{y:?}"));
                wheel(width - 200.0);
            }
            // 편집 모드인 채로 다른 문서를 연다
            6 => {
                check("scrolled-again", y[1] > 1.0, format!("{y:?}"));
                self.show_doc(SHORT.into());
            }
            7 => {
                check("top-after-switch", self.editing && y[1] == 0.0, format!("{y:?}"));
                wheel(width - 200.0);
            }
            8 => {
                check("scrolled-short", y[1] > 1.0, format!("{y:?}"));
                if let Ok(p) = std::env::var("MDEDIT_REPORT") {
                    let _ = std::fs::write(p, OUT.lock().unwrap().join("\n") + "\n");
                }
            }
            _ => {}
        }
    }

    /// 보기와 편집을 오갈 때 보던 줄이 맞는지 점검한다 (MDEDIT_STATE=modesync). 웹 주소를 여는 판정도 본다.
    fn mode_sync_script(&mut self, raw: &mut egui::RawInput) {
        static OUT: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        static KEPT: AtomicU32 = AtomicU32::new(0);
        const LONG: &str = "wiki/reference/formatting.md";
        let frame = FRAME.load(Ordering::Relaxed);
        if frame < 8 {
            return;
        }
        raw.focused = true;
        // 휠 스크롤은 여러 프레임에 걸쳐 움직이므로 단계 사이를 넉넉히 둔다
        if (frame - 8) % 30 != 0 {
            return;
        }
        let check = |name: &str, ok: bool, detail: String| OUT.lock().unwrap().push(format!("{} {name}: {detail}", if ok { "OK  " } else { "FAIL" }));
        let width = raw.screen_rect.map_or(1400.0, |r| r.width());
        let mut wheel = |x: f32| {
            raw.events.push(egui::Event::PointerMoved(egui::pos2(x, 400.0)));
            raw.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -120.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            });
        };
        let near = |a: Option<usize>, b: usize, tol: usize| a.is_some_and(|a| a.abs_diff(b) <= tol);
        let (body, edit, y) = (self.body_line, self.edit_line, self.pane_scroll);
        let cursor_line = self.cursor.map(|(p, _)| self.buffer.chars().take(p).filter(|&c| c == '\n').count());
        let kept = KEPT.load(Ordering::Relaxed) as usize;
        match (frame - 8) / 30 {
            0 => {
                self.show_doc(LONG.into());
                // 어떤 창 크기에서도 화면보다 훨씬 길게 만든다 (파일은 건드리지 않는다)
                self.source = self.source.repeat(4);
                self.render_source();
            }
            // 맨 위에서 들어가면 맨 위 그대로
            1 => {
                check("view-top", !self.editing && body == Some(0), format!("{body:?}"));
                self.start_edit();
            }
            2 => {
                check("top-stays-top", self.editing && edit == Some(0) && y[0] < 1.0 && y[1] < 1.0, format!("{edit:?} {y:?}"));
                self.perform(Action::ExitEdit);
            }
            3 => {
                check("view-top-after-exit", !self.editing && body == Some(0), format!("{body:?}"));
                wheel(width * 0.6);
            }
            4 | 5 => wheel(width * 0.6),
            // 보기 화면을 내린 뒤 편집으로
            6 => {
                let v = body.unwrap_or(0);
                check("view-scrolled", v > 5, format!("{body:?}"));
                KEPT.store(v as u32, Ordering::Relaxed);
                self.start_edit();
            }
            7 => {
                check("editor-at-view-line", self.editing && near(edit, kept, 1), format!("{edit:?} want {kept}"));
                check("preview-at-view-line", near(body, kept, 2), format!("{body:?} want {kept}"));
                check("cursor-at-view-line", cursor_line == Some(kept), format!("{cursor_line:?} want {kept}"));
                wheel(width / 3.0);
            }
            8 => wheel(width / 3.0),
            // 편집 칸을 내린 뒤 보기로
            9 => {
                let e = edit.unwrap_or(0);
                check("editor-scrolled", e > kept + 3, format!("{edit:?} from {kept}"));
                KEPT.store(e as u32, Ordering::Relaxed);
                self.perform(Action::ExitEdit);
            }
            10 => {
                check("view-at-edit-line", !self.editing && near(body, kept, 2), format!("{body:?} want {kept}"));
                self.start_edit();
            }
            11 => {
                check("round-trip", self.editing && near(edit, kept, 2), format!("{edit:?} want {kept}"));
                // 웹 주소만 브라우저로 넘긴다 (점검 중에는 실제로 띄우지 않는다)
                self.web_opened = None;
                self.open_web("file:///C:/Windows/System32/calc.exe");
                check("other-address-not-opened", self.web_opened.is_none() && self.notice.as_ref().is_some_and(|n| n.1), format!("{:?}", self.web_opened));
                self.open_web("https://commonmark.org");
                check("web-address-opened", self.web_opened.as_deref() == Some("https://commonmark.org"), format!("{:?}", self.web_opened));
                if let Ok(p) = std::env::var("MDEDIT_REPORT") {
                    let _ = std::fs::write(p, OUT.lock().unwrap().join("\n") + "\n");
                }
            }
            _ => {}
        }
    }

    /// 새로고침(F5)을 점검한다 (MDEDIT_STATE=refresh). 1초마다 하는 자동 확인은 멈춰 두고 F5만으로 바뀌는지 본다.
    fn refresh_script(&mut self, raw: &mut egui::RawInput) {
        static OUT: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        // 새로고침 전의 (맨 위 줄, 미리보기 위치, 이미지 높이)
        static KEPT: std::sync::Mutex<(usize, f32, f32)> = std::sync::Mutex::new((0, 0.0, 0.0));
        const DOC: &str = "wiki/reference/formatting.md";
        const NEW: &str = "wiki/tips/zz-new.md";
        const GONE: &str = "wiki/places/jeju/udo.md";
        const WORD: &str = "새로고침확인";
        let frame = FRAME.load(Ordering::Relaxed);
        if frame < 8 {
            return;
        }
        raw.focused = true;
        self.last_poll = std::time::Instant::now();
        if (frame - 8) % 30 != 0 {
            return;
        }
        let check = |name: &str, ok: bool, detail: String| OUT.lock().unwrap().push(format!("{} {name}: {detail}", if ok { "OK  " } else { "FAIL" }));
        // 떼지 않고 다시 누르면 egui가 되풀이된 입력으로 본다
        let f5 = |pressed: bool| egui::Event::Key { key: egui::Key::F5, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        let append = |v: &Viewer, rel: &str, text: &str| {
            let p = v.root.join(rel);
            let old = std::fs::read_to_string(&p).unwrap_or_default();
            // 수정 시각이 같은 값으로 남지 않게 조금 띄운다
            std::thread::sleep(std::time::Duration::from_millis(30));
            std::fs::write(p, old + text).unwrap();
        };
        let image_h = |v: &Viewer| v.image_sizes.values().next().map_or(0.0, |s| s.y);
        match (frame - 8) / 30 {
            0 => {
                self.show_doc(DOC.into());
                self.open_dirs.insert("wiki/plans".into());
            }
            1 => {
                let width = raw.screen_rect.map_or(1400.0, |r| r.width());
                raw.events.push(egui::Event::PointerMoved(egui::pos2(width * 0.6, 400.0)));
                raw.events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -150.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            // 밖에서 문서를 고치고, 문서를 만들고 지우고, 같은 이름의 그림을 바꾼다
            2 => {
                *KEPT.lock().unwrap() = (self.body_line.unwrap_or(0), 0.0, image_h(self));
                append(self, DOC, &format!("\n{WORD}\n"));
                append(self, NEW, "# 새 문서\n");
                std::fs::remove_file(self.root.join(GONE)).unwrap();
                let square = image::RgbImage::from_pixel(300, 300, image::Rgb([0x2a, 0x9d, 0x4a]));
                square.save(self.root.join("wiki/places/jeju/hallasan.png")).unwrap();
            }
            3 => {
                let stale = !self.source.contains(WORD) && !self.files.iter().any(|f| f == NEW) && self.files.iter().any(|f| f == GONE);
                check("stale-before", stale && image_h(self) == KEPT.lock().unwrap().2 && image_h(self) > 1.0, format!("{}", image_h(self)));
                raw.events.push(f5(true));
            }
            4 => {
                let kept = *KEPT.lock().unwrap();
                check("document", self.source.contains(WORD), String::new());
                check("new-file", self.files.iter().any(|f| f == NEW) && self.titles.get(NEW).is_some_and(|t| t == "새 문서"), String::new());
                check("deleted-file", !self.files.iter().any(|f| f == GONE), String::new());
                check("image", (image_h(self) - kept.2).abs() > 5.0, format!("{} -> {}", kept.2, image_h(self)));
                check("place-kept", kept.0 > 3 && self.body_line == Some(kept.0) && !self.editing, format!("{:?} want {}", self.body_line, kept.0));
                check("folders-kept", self.open_dirs.contains("wiki/plans"), String::new());
                check("note", self.refreshed.is_some(), String::new());
                // 누르고 있어서 되풀이된 입력으로는 다시 읽지 않는다
                self.refreshed = None;
                raw.events.push(f5(true));
            }
            5 => {
                check("held-key-ignored", self.refreshed.is_none(), String::new());
                raw.events.push(f5(false));
                // 저장하지 않은 글이 있을 때
                self.start_edit();
            }
            6 => {
                self.buffer.push_str("쓰던 글");
                append(self, "wiki/tips/zz-two.md", "# 둘\n");
                raw.events.extend([f5(true), f5(false)]);
            }
            7 => {
                let ok = self.editing && self.buffer.ends_with("쓰던 글") && !self.conflict && self.files.iter().any(|f| f == "wiki/tips/zz-two.md");
                check("unsaved-kept", ok, format!("conflict {}", self.conflict));
                append(self, DOC, "밖에서 고침\n");
                raw.events.extend([f5(true), f5(false)]);
            }
            8 => {
                check("unsaved-conflict", self.buffer.ends_with("쓰던 글") && self.conflict, format!("conflict {}", self.conflict));
                // 고친 것이 없는 편집 화면이면 새 내용을 가져온다
                self.conflict = false;
                self.load_current();
                append(self, DOC, "한 번 더\n");
                raw.events.extend([f5(true), f5(false)]);
            }
            9 => {
                check("clean-edit", self.editing && self.buffer.ends_with("한 번 더\n") && !self.conflict, String::new());
                self.perform(Action::ExitEdit);
                self.find.query = WORD.into();
                self.find_in_folder();
                check("hits-before", self.find.hits.len() == 1, format!("{}", self.find.hits.len()));
                // 목록에서 앞에 오는 문서에 같은 낱말을 넣는다. 다른 검색어를 치던 중이어도 결과의 검색어로 다시 찾는다.
                append(self, "README.md", &format!("\n{WORD}\n"));
                self.find.query = "다른 말".into();
                raw.events.extend([f5(true), f5(false)]);
            }
            10 => {
                let f = &self.find;
                let sel = f.hits.get(f.hits_sel).map(|h| h.path.as_str());
                check("hits-refreshed", f.hits.len() == 2 && f.query == "다른 말" && f.hits_query == WORD, format!("{}", f.hits.len()));
                check("hit-selection-kept", sel == Some(DOC), format!("{sel:?}"));
                // 창이 떠 있으면 새로고침하지 않는다
                self.refreshed = None;
                self.settings_open = true;
                raw.events.extend([f5(true), f5(false)]);
            }
            11 => {
                check("dialog-ignored", self.refreshed.is_none() && self.settings_open, String::new());
                self.settings_open = false;
                if let Ok(p) = std::env::var("MDEDIT_REPORT") {
                    let _ = std::fs::write(p, OUT.lock().unwrap().join("\n") + "\n");
                }
            }
            _ => {}
        }
    }

    /// Ctrl+Enter 줄바꿈을 실제 키 입력과 같은 이벤트 순서로 점검한다 (MDEDIT_STATE=breakkeys).
    /// 한글은 조합 중인 글자(Preedit)가 다음 키를 누르는 순간 확정(Commit)되고, 그 키가 같은 프레임에 뒤따라 들어온다.
    pub(crate) fn selftest_input(&mut self, raw: &mut egui::RawInput) {
        if std::env::var("MDEDIT_SHOT").is_err() {
            return;
        }
        match std::env::var("MDEDIT_STATE").as_deref() {
            Ok("breakkeys") => {}
            Ok("findkeys") => {
                self.find_key_script(raw);
                return;
            }
            Ok("scrolltop") => {
                self.scroll_script(raw);
                return;
            }
            Ok("follow") => {
                self.follow_script(raw);
                return;
            }
            Ok("refresh") => {
                self.refresh_script(raw);
                return;
            }
            Ok("modesync") => {
                self.mode_sync_script(raw);
                return;
            }
            // 편집 영역의 글을 모두 선택해 복사한다. 밖에서 Windows 클립보드를 읽어 같은지 본다.
            Ok("copy") => {
                raw.focused = true;
                match FRAME.load(Ordering::Relaxed) {
                    10 => {
                        self.find.select = Some((0, self.buffer.chars().count()));
                        self.focus_editor = true;
                    }
                    16 => raw.events.push(egui::Event::Copy),
                    _ => {}
                }
                return;
            }
            _ => return,
        }
        use egui::{Event, ImeEvent, Key, Modifiers};
        let pre = |t: &str| Event::Ime(ImeEvent::Preedit { text: t.into(), active_range_chars: None });
        let commit = |t: &str| Event::Ime(ImeEvent::Commit(t.into()));
        let text = |t: &str| Event::Text(t.into());
        let enter = |modifiers| Event::Key { key: Key::Enter, physical_key: Some(Key::Enter), pressed: true, repeat: false, modifiers };
        let ctrl = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
        let brk = "\\\n";
        // (이름, 프레임마다 넣을 이벤트 묶음, 기대하는 본문)
        let cases: Vec<(&str, Vec<Vec<Event>>, String)> = vec![
            ("english", vec![vec![text("abc")], vec![enter(ctrl)], vec![text("def")]], format!("startabc{brk}def")),
            ("hangul-composing", vec![vec![pre("한")], vec![commit("한"), enter(ctrl)], vec![pre("글")], vec![commit("글")]], format!("start한{brk}글")),
            ("hangul-committed", vec![vec![pre("한")], vec![commit("한")], vec![enter(ctrl)], vec![pre("글")], vec![commit("글")]], format!("start한{brk}글")),
            ("hangul-key-first", vec![vec![pre("한")], vec![enter(ctrl)], vec![commit("한")], vec![pre("글")], vec![commit("글")]], format!("start한{brk}글")),
            ("hangul-twice", vec![vec![pre("한")], vec![commit("한"), enter(ctrl)], vec![enter(ctrl)], vec![pre("글")], vec![commit("글")]], format!("start한{brk}\n글")),
            ("plain-enter", vec![vec![pre("한")], vec![commit("한"), enter(Modifiers::NONE)], vec![pre("글")], vec![commit("글")]], "start한\n글".to_string()),
        ];
        const SPAN: u32 = 24;
        let frame = FRAME.load(Ordering::Relaxed);
        if frame < 8 {
            return;
        }
        raw.focused = true;
        let (idx, at) = (((frame - 8) / SPAN) as usize, (frame - 8) % SPAN);
        static OUT: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        // 마지막으로 Ctrl+K: 조합 중에 눌러도 링크가 확정된 글자 뒤에 들어가야 한다
        if idx == cases.len() {
            let key = Event::Key { key: Key::K, physical_key: Some(Key::K), pressed: true, repeat: false, modifiers: ctrl };
            match at {
                0 => {
                    self.buffer = "start".into();
                    self.set_cursor = Some(5);
                }
                4 => raw.events.push(pre("한")),
                6 => raw.events.extend([commit("한"), key]),
                12 => {
                    let range = self.picker.as_ref().map(|p| p.range);
                    OUT.lock().unwrap().push(format!("{} link-composing: {range:?} {:?}", if range == Some((6, 6)) { "OK  " } else { "FAIL" }, self.buffer));
                    self.picker = None;
                }
                _ => {}
            }
            return;
        }
        if idx > cases.len() {
            if idx == cases.len() + 1 && at == 0 {
                if let Ok(p) = std::env::var("MDEDIT_REPORT") {
                    let _ = std::fs::write(p, OUT.lock().unwrap().join("\n") + "\n");
                }
            }
            return;
        }
        let (name, steps, want) = &cases[idx];
        if at == 0 {
            self.buffer = "start".into();
            self.set_cursor = Some(5);
        } else if at >= 4 && at % 2 == 0 {
            if let Some(events) = steps.get(((at - 4) / 2) as usize) {
                raw.events.extend(events.iter().cloned());
            }
        } else if at == SPAN - 1 {
            let ok = self.buffer == *want;
            OUT.lock().unwrap().push(format!("{} {name}: {:?}", if ok { "OK  " } else { "FAIL" }, self.buffer));
        }
    }

    pub(crate) fn selftest(&mut self, ctx: &egui::Context) {
        let Ok(shot) = std::env::var("MDEDIT_SHOT") else { return };
        let frame = FRAME.fetch_add(1, Ordering::Relaxed);
        if frame == 0 && std::env::var("MDEDIT_STATE").as_deref() != Ok("settings-read") {
            // 점검은 한국어 문구를 기준으로 한다. 영어 화면은 MDEDIT_LANG=en 으로 찍는다.
            // (settings-read는 저장된 언어가 그대로 적용됐는지 보려고 건드리지 않는다)
            let en = std::env::var("MDEDIT_LANG").is_ok_and(|l| l == "en");
            crate::lang::set(if en { crate::lang::Lang::En } else { crate::lang::Lang::Ko });
        }
        ctx.request_repaint();
        if frame == 5 {
            let state = std::env::var("MDEDIT_STATE").unwrap_or_default();
            match state.as_str() {
                "edit" | "breakkeys" | "copy" | "findkeys" => self.start_edit(),
                "type" => {
                    self.start_edit();
                    self.buffer.push_str("\n새로 쓴 문장입니다. [서귀포](seogwipo.md)\n\n> 미정: 추가 확인\n");
                }
                "picker" => {
                    self.start_edit();
                    let n = self.buffer.chars().count();
                    self.open_picker((n, n), false);
                    if let Some(p) = self.picker.as_mut() {
                        p.query = "jeju".into();
                    }
                }
                "newdoc" => self.open_new_doc("wiki/places", "seogwipo", None),
                "missing" => self.open_new_doc(
                    "wiki/places",
                    "other.md",
                    Some(trf!("{}: wiki/places/other.md\n새로 만들까요?", "{}: wiki/places/other.md\nCreate it?", crate::missing_label())),
                ),
                "import" => {
                    self.import = Some(ImportForm {
                        sources: vec!["C:/Users/someone/Documents/메모.md".into(), "C:/Users/someone/Documents/자료 정리.md".into()],
                        folder: "raw".into(),
                        error: None,
                    });
                }
                "confirm" => {
                    self.start_edit();
                    self.buffer.push('x');
                    self.confirm = Some(Action::Close);
                }
                "exit" => self.request_exit(ctx),
                "exitdirty" => {
                    self.start_edit();
                    self.buffer.push('x');
                    self.request_exit(ctx);
                }
                "conflict" => {
                    self.start_edit();
                    self.buffer.push('x');
                    self.conflict = true;
                }
                "flows" => self.run_flows(),
                "imgflows" => self.run_image_flows(),
                "treeflows" => self.run_tree_flows(),
                "keyflows" => self.run_key_flows(),
                "closeflows" => self.run_close_flows(),
                "findflows" => self.run_find_flows(),
                "find-view" => {
                    self.open_find(false);
                    self.find.query = "한라산".into();
                }
                "find-edit" => {
                    self.start_edit();
                    self.open_find(true);
                    self.find.query = "한라산".into();
                    self.find.with = "Hallasan".into();
                }
                "find-none" => {
                    self.open_find(false);
                    self.find.query = "없는 낱말".into();
                }
                "find-folder" => {
                    self.open_find(false);
                    self.find.query = "한라산".into();
                    self.find.folder = true;
                    self.find_in_folder();
                    self.open_hit(3);
                    self.find.hits_focus = true;
                }
                "welcome" => self.close_folder(),
                // 닫고 끝내면 다음 실행은 빈 화면으로 시작한다
                "close-exit" => {
                    self.close_folder();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                "selectdir" => {
                    self.selected = Some(("wiki/places/jeju".into(), true));
                    self.tree_focus = true;
                }
                "selectblur" => {
                    self.selected = Some(("wiki/timeline.md".into(), false));
                    self.tree_focus = false;
                }
                "narrow" => {
                    self.start_edit();
                    self.buffer.push('x');
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(760.0, 480.0)));
                }
                "delete" => self.tree_command(TreeCmd::Delete("wiki/places/jeju/hallasan.md".into(), false)),
                "deletedir" => {
                    self.start_edit();
                    self.buffer.push('x');
                    self.tree_command(TreeCmd::Delete("wiki/places/jeju".into(), true));
                }
                "newfolder" => self.tree_command(TreeCmd::NewFolder("wiki/places".into())),
                "rename" => self.tree_command(TreeCmd::Rename("wiki/places/jeju/hallasan.md".into(), false)),
                "renamedir" => self.tree_command(TreeCmd::Rename("wiki/places/jeju".into(), true)),
                "renameerr" => {
                    self.tree_command(TreeCmd::Rename("wiki/places/jeju/hallasan.md".into(), false));
                    if let Some(f) = self.name_form.as_mut() {
                        f.name = "udo.md".into();
                    }
                    self.apply_name_form();
                }
                "imgdialog" => {
                    self.start_edit();
                    self.image_form = Some(ImageForm {
                        paths: Vec::new(),
                        outside: vec!["C:/Users/someone/Pictures/한라산 일출.png".into(), "C:/Users/someone/Pictures/지도.jpg".into()],
                        folder: self.default_image_folder(),
                        remember: false,
                        error: None,
                    });
                }
                "settings" => self.settings_open = true,
                // 설정이 다음 실행까지 남는지: 값을 바꾸고 정상 종료한 뒤, 다음 실행에서 읽어 적는다
                "settings-write" => {
                    self.outside_image = OutsideImage::Copy;
                    self.image_folder = "그림".into();
                    self.lang_choice = crate::lang::Choice::En;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                "settings-read" => {
                    if let Ok(report) = std::env::var("MDEDIT_REPORT") {
                        let _ = std::fs::write(report, format!(
                            "{:?} {} lang={} now={:?} system={:?} closed={} current={:?}\n",
                            self.outside_image,
                            self.image_folder,
                            self.lang_choice.key(),
                            crate::lang::get(),
                            crate::lang::system(),
                            self.closed,
                            self.current
                        ));
                    }
                }
                "split30" | "split70" => {
                    self.start_edit();
                    self.split = if state == "split30" { 0.3 } else { 0.7 };
                }
                "splitmin" => {
                    self.start_edit();
                    self.split = 0.01;
                }
                "break" => {
                    self.start_edit();
                    self.buffer = "# 줄바꿈 확인\n\n첫 줄\\\n둘째 줄\\\n셋째 줄\n\n그냥 엔터\n이어 붙는 줄\n".into();
                }
                _ => {}
            }
        }
        let waited = std::env::var("MDEDIT_WAIT_MS").ok().and_then(|s| s.parse().ok()).is_none_or(|ms: u64| START.get().is_some_and(|t| t.elapsed().as_millis() as u64 >= ms));
        START.get_or_init(std::time::Instant::now);
        if frame >= 25 && waited && !SHOT.swap(true, Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                let (w, h) = (img.width() as u32, img.height() as u32);
                let ok = image::RgbaImage::from_raw(w, h, img.as_raw().to_vec()).is_some_and(|i| i.save(&shot).is_ok());
                std::process::exit(if ok { 0 } else { 2 });
            })));
        }
    }
}
