use crate::lang::{self, Text};
use crate::layout::Rc4;
use crate::popup::{self, client, wrap};
use crate::ui::{Colors, Font, Painter, paint, text_width};
use crate::update::number;
use std::cell::{Cell, RefCell};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const CLASS: PCWSTR = w!("KansoNews");
pub const TITLE: &str = "What's New";

pub type Note = (&'static str, &'static [Text]);

pub const NOTES: &[Note] = &[
    ("0.4.0", &[
        ["Ctrl+N opens a new window, and Ctrl+Shift+N a private window that leaves no history", "Ctrl+N で新しいウィンドウ、Ctrl+Shift+N で履歴を残さないシークレットウィンドウを開けます", "按 Ctrl+N 打开新窗口，按 Ctrl+Shift+N 打开不留记录的无痕窗口"],
        ["Right-click a tab for a menu: reload, pin, group, close and close other tabs", "タブを右クリックするとメニューが出ます。再読み込み・ピン留め・グループ・閉じる・ほかのタブを閉じる が選べます", "右键点击标签页会显示菜单，可重新加载、固定、分组、关闭或关闭其他标签页"],
        ["Pinned tabs show only their icon, next to the home button, and are always reopened at the next start", "ピン留めしたタブは、ホームボタンの右にアイコンだけで並びます。次に起動したときも必ず残ります", "固定的标签页仅显示图标，排在主页按钮右侧，下次启动时始终保留"],
        ["Tab groups with a name and a color. Click the group name to hide or show its tabs. The tab you are viewing stays", "タブをグループにまとめて、名前と色を付けられます。グループの名前を押すと、中のタブを隠したり出したりできます。今見ているタブは残ります", "可将标签页分组并设置名称和颜色。点击分组名称可收起或展开其中的标签页，正在查看的标签页会保留"],
        ["Right-click a tab or a group name and choose Never unload to keep it in memory", "タブやグループの名前を右クリックして「アンロードしない」を選ぶと、メモリに残したままにできます", "右键点击标签页或分组名称并选择“不释放”，即可让其保留在内存中"],
        ["Right-click a bookmark and choose Edit link to change where it goes. This also works inside folders", "ブックマークを右クリックして「リンクを編集」を選ぶと、開く先を変えられます。フォルダーの中でも使えます", "右键点击书签并选择“编辑链接”，即可更改其网址，在文件夹内同样可用"],
        ["On/off settings are now squares: filled when on, only an outline when off", "オン・オフの設定を四角にしました。塗りつぶしがオン、枠だけがオフです", "开关设置改为方框：填满为开，仅有边框为关"],
        ["Press Ctrl+Shift+O to manage bookmarks: search, move, rename, sort and delete them in one place. It replaces the list on the right side", "Ctrl+Shift+O でブックマークの管理画面が開きます。検索・移動・名前の変更・並べ替え・削除をまとめてできます。右側に出る一覧はなくしました", "按 Ctrl+Shift+O 打开书签管理，可集中搜索、移动、重命名、排序和删除。原右侧的书签列表已移除"],
        ["Bookmarks and folders inside a folder of the bookmarks bar can be dragged", "ブックマークバーのフォルダーを開いた中でも、ブックマークやフォルダーをドラッグで動かせます", "在书签栏的文件夹中，也可以拖动书签和文件夹"],
        ["Import bookmarks was added to the … menu under Bookmarks and history", "「…」の「ブックマークと履歴」に「ブックマークをインポート」を足しました", "“…”菜单的“书签和浏览记录”中新增“导入书签”"],
        ["Translate selected text by right-clicking it, or a whole page with Ctrl+Shift+X. The text is sent to Google Translate", "選んだ文字を右クリックすると翻訳できます。ページ全体は Ctrl+Shift+X で訳せます。文字は Google 翻訳に送られます", "右键点击所选文字即可翻译，按 Ctrl+Shift+X 可翻译整个网页。文字会发送至 Google 翻译"],
        ["Closing a window or tab asks first if that would stop a download", "ウィンドウやタブを閉じるとダウンロードが止まるときは、閉じる前に確認します", "关闭窗口或标签页会中断下载时，会先询问"],
        ["The download list now shows progress as it happens, and downloads started from a tab that has closed are followed to the end. A download that starts over after a lost connection stays on one line", "ダウンロードの一覧で、進み具合がその場で変わるようにしました。始めたタブを閉じても、最後まで正しく表示します。通信が切れて受信をやり直しても、1つの行のまま表示します", "下载列表会实时显示进度。即使开始下载的标签页已关闭，也会正确显示到完成。连接中断后重新下载时，仍只显示为一行"],
        ["Closing a tab opens the home page when all other tabs are unloaded, instead of loading one of them", "タブを閉じたとき、ほかのタブがすべてアンロードされていれば、読み込み直さずにホームを開きます", "关闭标签页时，如果其他标签页均已释放，则打开主页，而不会重新加载它们"],
        ["If HyperDownload is installed, downloads are sent to it. If it cannot take one, Kanso downloads the file itself", "HyperDownload が入っていれば、ダウンロードを渡します。渡せないときは、これまでどおり Kanso が保存します", "如已安装 HyperDownload，下载会交给它处理。无法交给它时，由 Kanso 自行下载"],
        ["A Windows notification appears when a new version of Kanso has been installed", "Kanso の新しい版が入ると、Windows の通知でお知らせします", "Kanso 新版本安装后，会显示 Windows 通知"],
        ["The first start asks whether to make Kanso the default browser", "最初に開いたときに、既定のブラウザにするかどうかを聞きます", "首次启动时会询问是否设为默认浏览器"],
        ["YouTube videos wait for you to press play when a tab is opened or Kanso starts", "YouTubeの動画は、タブを開いたときも起動し直したときも、再生を押すまで始まりません", "打开标签页或重新启动时，YouTube 视频会等您按下播放才开始"],
        ["YouTube's theater mode is remembered after Kanso is closed", "YouTubeのシアターモードを、Kansoを閉じても覚えています", "关闭 Kanso 后仍会记住 YouTube 的影院模式"],
        ["With the address bar below the tabs, the reload button is at the left end of the address bar row", "アドレスバーがタブの下にあるとき、再読み込みボタンをその段の左端に置きました", "地址栏位于标签页下方时，重新加载按钮位于该行最左侧"],
    ]),
    ("0.3.0", &[
        ["After an update, Kanso shows what is new. You can see it again under Settings > Other", "新しい版になったとき、何が変わったかを表示します。設定の「その他」からいつでも見直せます", "更新后会显示新增内容。可随时在“设置 > 其他”中再次查看"],
        ["The address bar below the tabs is shorter, and its text starts at the left", "タブの下の段のアドレスバーを短くし、文字を左に寄せました", "标签页下方的地址栏变短，文字靠左显示"],
        ["A home button replaces new tabs. Home is always there without taking up space in the tab bar, and whatever you open from it gets its own tab", "新しいタブの代わりにホームボタンを付けました。ホームはタブバーの場所を取らず、そこから検索や移動をすると新しいタブで開きます", "以主页按钮取代新标签页。主页始终存在且不占用标签栏，从主页打开的内容会在新标签页中显示"],
        ["On the home page the address bar moves to the middle of the page, leaving more room for tabs", "ホームではアドレスバーが画面の中に移り、上のタブの場所が広くなります", "在主页上，地址栏移到页面中间，为标签页留出更多空间"],
        ["Choose what the home page shows: often visited sites, bookmarks or nothing. Shortcuts are now larger, at the bottom right", "ホームに出すものを選べます（よく見るサイト・ブックマーク・なし）。ショートカット一覧は右下に大きく出します", "可选择主页显示的内容：常访问的网站、书签或不显示。快捷键列表移至右下角并加大"],
        ["Settings, the theme editor and questions open as popups over Kanso. Esc closes them", "設定・テーマ作り・確認は、Kanso の画面に重ねて出ます。Esc で閉じます", "设置、主题编辑和确认会以弹出层显示在 Kanso 上，按 Esc 关闭"],
        ["The address bar is easier to see. The site name is brighter, and a lock marks encrypted sites", "アドレスバーを見やすくしました。サイトの名前が明るく出て、暗号化されたサイトには鍵の印が付きます", "地址栏更清晰：网站名称更明亮，加密网站带锁形标记"],
        ["With the address bar below the tabs, it is shorter and in the middle", "アドレスバーをタブの下に置いたときは、短くして真ん中に出ます", "地址栏位于标签页下方时，会缩短并居中"],
        ["Right-click selected text on a page to search for it", "ページの文字を選んで右クリックすると、その言葉を検索できます", "在网页上选中文字后右键单击即可搜索"],
        ["Tabs keep their full width until the row is full, then all shrink little by little", "タブは、置く場所がなくなるまで同じ幅のままで、そのあと全部が少しずつ縮みます", "标签页在占满一行之前保持原宽度，之后一起逐渐变窄"],
        ["Settings > Appearance > Tab layout: shrink, scroll, list, or shrink and show the name", "タブの表示方法を選べます（設定の「外観」：縮小・スクロール・一覧・縮小して名前を表示）", "可在“设置 > 外观”中选择标签页较多时的显示方式：缩小、滚动、列表或悬浮名称"],
        ["YouTube videos no longer start by themselves when an unloaded tab is opened again", "解放されたYouTubeのタブを開き直しても、動画が勝手に再生されません", "重新打开已释放的 YouTube 标签页时，视频不再自动播放"],
        ["Settings have shorter, clearer names", "設定項目の名前を、短くわかりやすくしました", "设置项目的名称更简短易懂"],
        ["The interface size setting is gone. Everything now uses the large size, including the tab bar, address bar and bookmarks bar", "「画面の大きさ」の設定をなくし、タブバーなども含めて、すべて「大」の大きさにそろえました", "取消了“界面大小”设置，包括标签栏、地址栏和书签栏在内，全部统一为大尺寸"],
        ["The “…” menu is smaller", "「…」のメニューを小さくしました", "“…”菜单变小了"],
        ["The vertical tab list has been removed. Use the tabs at the top, or search them from the palette", "縦のタブ一覧をなくしました。上のタブか、パレットのタブ検索を使ってください", "已移除垂直标签页列表。请使用顶部标签页，或在面板中搜索标签页"],
    ]),
    ("0.2.0", &[
        ["Kanso updates itself. You can turn this off in Settings", "新しい版が自動で入ります。設定で止めることもできます", "Kanso 会自动更新，可在设置中关闭"],
        ["English, Japanese and Simplified Chinese", "英語、日本語、中国語（簡体字）から選べます", "支持英语、日语和简体中文"],
        ["The “…” button opens a menu, and Settings has a search box", "「…」でメニューが開きます。設定の画面では検索ができます", "“…”按钮可打开菜单，设置中新增搜索框"],
        ["Make your own themes, and choose a large, medium or small interface", "自分のテーマを作れます。画面の大きさは大・中・小から選べます", "可自制主题，并选择大、中、小三种界面大小"],
        ["A “+” button for new tabs, and a setting to make Kanso the default browser", "新しいタブを開く「+」ボタンと、既定のブラウザにする設定を追加しました", "新增打开标签页的“+”按钮和设为默认浏览器的选项"],
    ]),
];

pub fn since(seen: Option<&str>) -> &'static [Note] {
    let old = seen.and_then(number);
    let n = NOTES.iter().take_while(|n| old.is_none_or(|o| number(n.0) > Some(o))).count();
    &NOTES[..n]
}

struct Line {
    text: String,
    y: i32,
    head: bool,
    dot: bool,
}

struct News {
    hwnd: HWND,
    lines: Vec<Line>,
    colors: Colors,
    font: Font,
    hot: bool,
}

thread_local! {
    static S: RefCell<Option<News>> = const { RefCell::new(None) };
    static WINDOW: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
}

fn build(f: &Font, width: i32, notes: &[Note]) -> (Vec<Line>, i32) {
    let room = width - 8 * f.cw;
    let step = f.lh * 5 / 4;
    let mut y = f.lh * 3;
    let mut v = vec![];
    for (version, items) in notes {
        v.push(Line { text: format!("Kanso {version}"), y, head: true, dot: false });
        y += f.lh * 7 / 4;
        for t in *items {
            for (i, text) in wrap(lang::pick(*t), |s| text_width(f, s) <= room).into_iter().enumerate() {
                v.push(Line { text, y, head: false, dot: i == 0 });
                y += step;
            }
            y += f.lh / 3;
        }
        y += f.lh * 2 / 3;
    }
    (v, y + f.lh * 7 / 2)
}

fn button(f: &Font, all: Rc4) -> Rc4 {
    let w = 24 * f.cw;
    Rc4 { x: (all.w - w) / 2, y: all.h - f.lh * 3, w, h: f.lh * 2 }
}

impl News {
    fn at(&self, lp: LPARAM) -> bool {
        button(&self.font, client(self.hwnd)).contains(lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32)
    }

    fn draw(&self, p: &Painter, all: Rc4) {
        let (c, f) = (self.colors, &self.font);
        p.fill(all, c.panel);
        p.text(Rc4 { x: 3 * f.cw, y: f.lh, w: all.w - 5 * f.cw, h: f.lh }, TITLE, c.text);
        for l in &self.lines {
            let r = Rc4 { x: 3 * f.cw, y: l.y, w: all.w - 5 * f.cw, h: f.lh };
            if l.head {
                p.text(r, &l.text, c.accent);
                continue;
            }
            if l.dot {
                p.text(r, "・", c.dim);
            }
            p.text(Rc4 { x: r.x + 2 * f.cw, w: r.w - 2 * f.cw, ..r }, &l.text, c.text);
        }
        let b = button(f, all);
        if self.hot {
            p.pill(Rc4 { x: b.x - 2, y: b.y - 2, w: b.w + 4, h: b.h + 4 }, c.text);
        }
        p.pill(b, c.accent);
        p.text_center(b, tr!("Close (Esc)", "閉じる（Esc）", "关闭（Esc）"), popup::on(c.accent));
    }
}

pub fn open(owner: HWND, mut notes: &'static [Note], colors: Colors, font: Font) {
    close();
    if notes.is_empty() {
        return;
    }
    let Some(hwnd) = popup::make(owner, CLASS, wndproc, TITLE) else { return };
    let m = popup::screen(owner);
    let w = (96 * font.cw).min((m.right - m.left) * 9 / 10);
    let (mut lines, mut h) = build(&font, w, notes);
    while h > (m.bottom - m.top) * 8 / 10 && notes.len() > 1 {
        notes = &notes[..notes.len() - 1];
        (lines, h) = build(&font, w, notes);
    }
    popup::place(hwnd, owner, w, h);
    popup::border(hwnd, colors);
    S.set(Some(News { hwnd, lines, colors, font, hot: false }));
    WINDOW.set(hwnd);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
}

pub fn close() {
    let h = WINDOW.replace(HWND::default());
    if !h.is_invalid() {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let mut done = m == WM_CLOSE || m == WM_KEYDOWN && VIRTUAL_KEY(wp.0 as u16) == VK_ESCAPE;
        let r = S.with(|c| {
            let mut c = c.try_borrow_mut().ok()?;
            let s = c.as_mut().filter(|s| s.hwnd == hwnd)?;
            match m {
                WM_PAINT => paint(hwnd, &s.font, s.colors, |p, all| s.draw(p, all)),
                WM_ERASEBKGND => return Some(LRESULT(1)),
                WM_MOUSEMOVE => {
                    let hot = s.at(lp);
                    if std::mem::replace(&mut s.hot, hot) != hot {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
                WM_LBUTTONUP => done = s.at(lp),
                _ => return None,
            }
            Some(LRESULT(0))
        });
        if done {
            close();
            return LRESULT(0);
        }
        if m == WM_DESTROY {
            if WINDOW.get() == hwnd {
                WINDOW.set(HWND::default());
            }
            let _old = S.with(|c| c.try_borrow_mut().ok().and_then(|mut c| c.take_if(|s| s.hwnd == hwnd)));
        }
        r.unwrap_or_else(|| DefWindowProcW(hwnd, m, wp, lp))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_version_has_notes() {
        assert_eq!(NOTES[0].0, crate::update::VERSION);
        assert!(NOTES.windows(2).all(|n| number(n[0].0) > number(n[1].0)));
        assert!(NOTES.iter().all(|n| !n.1.is_empty() && n.1.iter().flatten().all(|t| !t.is_empty())));
    }

    #[test]
    fn only_unseen_versions_are_shown() {
        assert_eq!(since(None).len(), NOTES.len());
        assert_eq!(since(Some("0.2.0")).last().map(|n| n.0), Some("0.3.0"));
        assert!(since(Some(crate::update::VERSION)).is_empty() && since(Some("99.0.0")).is_empty());
    }
}
