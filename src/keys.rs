use crate::lang::Text;
use std::collections::{BTreeMap, HashMap};

pub const CTRL: u8 = 1;
pub const SHIFT: u8 = 2;
pub const ALT: u8 = 4;

pub type Key = (u8, u16);

macro_rules! actions {
    ($($v:ident $id:literal $key:literal $label:tt)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Action { $($v),* }
        impl Action {
            pub const ALL: &'static [Action] = &[$(Action::$v),*];
            pub fn id(self) -> &'static str { match self { $(Action::$v => $id),* } }
            pub fn default_key(self) -> &'static str { match self { $(Action::$v => $key),* } }
            pub fn label(self) -> &'static str { match self { $(Action::$v => crate::lang::pick($label)),* } }
        }
    };
}

actions! {
    Palette "palette" "Ctrl+K" ["Open the palette", "パレットを開く", "打开面板"]
    Commands "commands" "Ctrl+Shift+P" ["Choose a command", "コマンドを選ぶ", "选择命令"]
    Open "open" "Ctrl+L" ["Open a URL or search", "URLを開く・検索する", "打开网址或搜索"]
    Links "links" "Ctrl+G" ["Choose a link on the page", "ページ内のリンクを選ぶ", "选择页面中的链接"]
    TabNew "tab_new" "Ctrl+T" ["Open home", "ホームを開く", "打开主页"]
    WindowNew "window_new" "Ctrl+N" ["New window", "新しいウィンドウを開く", "打开新窗口"]
    WindowSecret "window_secret" "Ctrl+Shift+N" ["New private window", "新しいシークレットウィンドウを開く", "打开新的无痕窗口"]
    Import "import" "" ["Import passwords and bookmarks", "パスワードとブックマークをインポート", "导入密码和书签"]
    Settings "settings" "Ctrl+," ["Open settings", "設定を開く", "打开设置"]
    Themes "themes" "" ["Change theme (colors)", "テーマ（配色）を変える", "更换主题（配色）"]
    Fonts "fonts" "" ["Change font", "フォント（文字の形）を変える", "更换字体"]
    TwoRows "two_rows" "" ["Move the address bar beside or below the tabs", "アドレスバーを1段・2段に切り替える", "切换地址栏为一行或两行"]
    SearchEngine "search_engine" "" ["Choose the search engine", "検索エンジンを選ぶ", "选择搜索引擎"]
    Setup "setup" "" ["Show the first-run setup at the next start", "次の起動時に初期設定をやり直す", "下次启动时再次显示初始设置画面"]
    Startup "startup" "" ["Choose what opens at startup", "起動したときに開くものを選ぶ", "选择启动时打开的内容"]
    Extensions "extensions" "Ctrl+Shift+E" ["Open or add extensions", "拡張機能を開く・追加する", "打开或添加扩展程序"]
    AdBlock "ad_block" "" ["Turn the ad blocker on or off", "広告ブロックを入れる・外す", "启用或停用广告拦截"]
    TabClose "tab_close" "Ctrl+W" ["Close tab", "タブを閉じる", "关闭标签页"]
    TabReopen "tab_reopen" "Ctrl+Shift+T" ["Reopen closed tab", "閉じたタブを開き直す", "重新打开关闭的标签页"]
    TabNext "tab_next" "Ctrl+Tab" ["Next tab", "次のタブへ", "下一个标签页"]
    TabPrev "tab_prev" "Ctrl+Shift+Tab" ["Previous tab", "前のタブへ", "上一个标签页"]
    Tabs "tabs" "Ctrl+Shift+A" ["Search tabs", "タブを検索する", "搜索标签页"]
    TabKeep "tab_keep" "" ["Keep this site in memory, or stop keeping it", "このサイトを常にアクティブにする・戻す", "让此网站始终保持活动，或恢复"]
    TabPin "tab_pin" "" ["Pin or unpin tab", "タブをピン留めする・外す", "固定或取消固定标签页"]
    TabGroup "tab_group" "" ["Put the tab in a new group", "タブを新しいグループに入れる", "将标签页加入新分组"]
    Tab1 "tab_1" "Ctrl+1" ["Go to tab 1", "タブ1へ", "转到标签页 1"]
    Tab2 "tab_2" "Ctrl+2" ["Go to tab 2", "タブ2へ", "转到标签页 2"]
    Tab3 "tab_3" "Ctrl+3" ["Go to tab 3", "タブ3へ", "转到标签页 3"]
    Tab4 "tab_4" "Ctrl+4" ["Go to tab 4", "タブ4へ", "转到标签页 4"]
    Tab5 "tab_5" "Ctrl+5" ["Go to tab 5", "タブ5へ", "转到标签页 5"]
    Tab6 "tab_6" "Ctrl+6" ["Go to tab 6", "タブ6へ", "转到标签页 6"]
    Tab7 "tab_7" "Ctrl+7" ["Go to tab 7", "タブ7へ", "转到标签页 7"]
    Tab8 "tab_8" "Ctrl+8" ["Go to tab 8", "タブ8へ", "转到标签页 8"]
    Tab9 "tab_9" "Ctrl+9" ["Go to the last tab", "最後のタブへ", "转到最后一个标签页"]
    SplitRight "split_right" "Ctrl+\\" ["Split right", "右に分割する", "向右分屏"]
    SplitDown "split_down" "Ctrl+Shift+\\" ["Split down", "下に分割する", "向下分屏"]
    PaneClose "pane_close" "Ctrl+Shift+W" ["Close pane (keep the tab)", "ペインを閉じる（タブは残す）", "关闭窗格（保留标签页）"]
    FocusLeft "focus_left" "Alt+H" ["Go to the pane on the left", "左のペインへ", "转到左侧窗格"]
    FocusDown "focus_down" "Alt+J" ["Go to the pane below", "下のペインへ", "转到下方窗格"]
    FocusUp "focus_up" "Alt+K" ["Go to the pane above", "上のペインへ", "转到上方窗格"]
    FocusRight "focus_right" "Alt+L" ["Go to the pane on the right", "右のペインへ", "转到右侧窗格"]
    ResizeLeft "resize_left" "Alt+Shift+H" ["Move the divider left", "境界線を左へ動かす", "向左移动分隔线"]
    ResizeDown "resize_down" "Alt+Shift+J" ["Move the divider down", "境界線を下へ動かす", "向下移动分隔线"]
    ResizeUp "resize_up" "Alt+Shift+K" ["Move the divider up", "境界線を上へ動かす", "向上移动分隔线"]
    ResizeRight "resize_right" "Alt+Shift+L" ["Move the divider right", "境界線を右へ動かす", "向右移动分隔线"]
    Back "back" "Alt+Left" ["Go back", "前のページへ戻る", "后退"]
    Forward "forward" "Alt+Right" ["Go forward", "次のページへ進む", "前进"]
    Reload "reload" "Ctrl+R" ["Reload", "再読み込みする", "重新加载"]
    VideoOnly "video_only" "Ctrl+Shift+Y" ["Switch YouTube video-only view on or off", "YouTubeを動画だけの表示にする・戻す", "切换 YouTube 仅视频显示"]
    BookmarkToggle "bookmark_toggle" "Ctrl+D" ["Add or remove bookmark", "ブックマークに追加・解除する", "添加或移除书签"]
    BookmarkBar "bookmark_bar" "Ctrl+Shift+B" ["Show or hide the bookmarks bar", "ブックマークバーの表示・非表示", "显示或隐藏书签栏"]
    Bookmarks "bookmarks" "" ["Search bookmarks", "ブックマークを検索する", "搜索书签"]
    BookmarkManage "bookmark_manage" "Ctrl+Shift+O" ["Manage bookmarks", "ブックマークを管理する", "管理书签"]
    BookmarkImport "bookmark_import" "" ["Import bookmarks", "ブックマークをインポート", "导入书签"]
    History "history" "Ctrl+H" ["Search history", "履歴を検索する", "搜索浏览记录"]
    Downloads "downloads" "Ctrl+J" ["Show downloads", "ダウンロードしたものを見る", "查看下载内容"]
    HistoryClear "history_clear" "" ["Clear all browsing history", "閲覧履歴の一覧をすべて消す", "清除全部浏览记录"]
    ProfileAsk "profile_ask" "" ["Show or skip the profile picker at startup", "起動時のプロファイル選択画面を出す・出さない", "启动时显示或跳过用户配置选择画面"]
    Profiles "profiles" "Ctrl+Shift+M" ["Switch or create a profile", "プロファイルを切り替える・作る", "切换或新建用户配置"]
    PasswordFill "password_fill" "Ctrl+Shift+L" ["Fill in a saved password", "保存したパスワードを入力する", "填入已保存的密码"]
    PasswordsClear "passwords_clear" "" ["Delete all imported passwords", "インポートしたパスワードをすべて削除", "删除全部导入的密码"]
    Translate "translate_page" "Ctrl+Shift+X" ["Translate page, or show the original", "ページを翻訳する・元に戻す", "翻译网页或显示原文"]
    TranslateText "translate_text" "" ["Translate selected text", "選択した文字を翻訳する", "翻译所选文字"]
    CopyUrl "copy_url" "Ctrl+Shift+C" ["Copy URL", "URLをコピーする", "复制网址"]
    External "open_external" "" ["Open in the default browser", "既定のブラウザで開く", "用默认浏览器打开"]
    Fullscreen "fullscreen" "F11" ["Toggle full screen", "全画面表示を切り替える", "切换全屏"]
    FreeMemory "free_memory" "" ["Unload all hidden tabs to free memory", "表示していないタブをすべて解放", "释放全部未显示的标签页"]
    Config "config" "" ["Open the settings file", "設定ファイルを開く", "打开设置文件"]
    DevTools "devtools" "" ["Open developer tools", "開発者ツールを開く", "打开开发者工具"]
}

pub const GROUPS: [(Text, Text, &[Action]); 7] = {
    use Action::*;
    [
        (["Settings", "設定", "设置"], ["Appearance, search, startup, privacy, memory", "外観・一般・セキュリティ・メモリ", "外观、搜索、启动、安全、内存"], &[Settings]),
        (["Tabs", "タブ", "标签页"], ["Open, close, reopen, search", "開く・閉じる・開き直す・探す", "打开、关闭、重新打开、搜索"], &[TabNew, WindowNew, WindowSecret, TabClose, TabReopen, Tabs, TabNext, TabPrev, TabPin, TabGroup, TabKeep, FreeMemory]),
        (["Page", "ページ", "页面"], ["Reload, downloads, copy URL, full screen", "再読み込み・ダウンロード・URLのコピー・全画面", "重新加载、下载、复制网址、全屏"], &[Open, Back, Forward, Reload, VideoOnly, Links, Translate, TranslateText, Downloads, CopyUrl, External, Fullscreen, DevTools]),
        (["Bookmarks and history", "ブックマークと履歴", "书签和浏览记录"], ["Add, organize, import, search, clear", "追加・整理・インポート・検索・消去", "添加、整理、导入、搜索、清除"], &[BookmarkToggle, BookmarkBar, BookmarkManage, BookmarkImport, Bookmarks, History, HistoryClear]),
        (
            ["Split view", "画面の分割", "分屏"], ["Show pages side by side", "左右や上下に並べて表示", "左右或上下并排显示"],
            &[SplitRight, SplitDown, PaneClose, FocusLeft, FocusDown, FocusUp, FocusRight, ResizeLeft, ResizeDown, ResizeUp, ResizeRight],
        ),
        (["Profiles and passwords", "プロファイルとパスワード", "用户配置和密码"], ["Switch, fill in, import", "切り替え・入力・インポート", "切换、填入、导入"], &[Profiles, PasswordFill, Import, PasswordsClear]),
        (["Extensions and ad blocker", "拡張機能と広告ブロック", "扩展程序和广告拦截"], ["Open, add, block ads", "開く・追加する・広告を消す", "打开、添加、拦截广告"], &[Extensions, AdBlock]),
    ]
};

pub fn parse(s: &str) -> Option<Key> {
    let mut mods = 0;
    let mut rest = s.trim();
    loop {
        let low = rest.to_ascii_lowercase();
        let (m, n) = if low.starts_with("ctrl+") {
            (CTRL, 5)
        } else if low.starts_with("shift+") {
            (SHIFT, 6)
        } else if low.starts_with("alt+") {
            (ALT, 4)
        } else {
            break;
        };
        mods |= m;
        rest = &rest[n..];
    }
    let k = rest.to_ascii_uppercase();
    let b = k.as_bytes();
    let vk = match k.as_str() {
        _ if b.len() == 1 && b[0].is_ascii_alphanumeric() => b[0] as u16,
        "TAB" => 0x09,
        "ENTER" => 0x0D,
        "ESC" => 0x1B,
        "SPACE" => 0x20,
        "PAGEUP" => 0x21,
        "PAGEDOWN" => 0x22,
        "END" => 0x23,
        "HOME" => 0x24,
        "LEFT" => 0x25,
        "UP" => 0x26,
        "RIGHT" => 0x27,
        "DOWN" => 0x28,
        "DELETE" => 0x2E,
        ";" => 0xBA,
        "=" => 0xBB,
        "," => 0xBC,
        "-" => 0xBD,
        "." => 0xBE,
        "/" => 0xBF,
        "`" => 0xC0,
        "[" => 0xDB,
        "\\" => 0xDC,
        "]" => 0xDD,
        "'" => 0xDE,
        _ => {
            let n: u16 = k.strip_prefix('F')?.parse().ok()?;
            if !(1..=24).contains(&n) {
                return None;
            }
            0x6F + n
        }
    };
    let function = (0x70..=0x87).contains(&vk);
    (function || mods & (CTRL | ALT) != 0).then_some((mods, vk))
}

const RETIRED: [&str; 2] = ["sidebar", "bookmark_tree"];

#[derive(Default)]
pub struct KeyMap {
    map: HashMap<Key, Action>,
    names: HashMap<Action, String>,
    pub errors: Vec<String>,
}

impl KeyMap {
    pub fn new(user: &BTreeMap<String, String>) -> Self {
        let mut km = KeyMap::default();
        for id in user.keys() {
            if !RETIRED.contains(&id.as_str()) && !Action::ALL.iter().any(|a| a.id() == id) {
                km.errors.push(trf!("[keys] There is no command named {id}", "[keys] {id} という操作はありません", "[keys] 没有名为 {id} 的操作"));
            }
        }
        for pass in 0..2 {
            for &a in Action::ALL {
                let (s, mine) = match user.get(a.id()) {
                    Some(s) => (s.as_str(), true),
                    None => (a.default_key(), false),
                };
                if mine != (pass == 0) || s.is_empty() {
                    continue;
                }
                match parse(s) {
                    None => km.errors.push(trf!("[keys] {}: \"{s}\" cannot be used", "[keys] {} の \"{s}\" は使えません", "[keys] {} 不能使用 \"{s}\"", a.id())),
                    Some(k) if km.map.contains_key(&k) => {
                        if mine {
                            km.errors.push(trf!("[keys] {s} is used twice", "[keys] {s} が重複しています", "[keys] {s} 重复"));
                        }
                    }
                    Some(k) => {
                        km.map.insert(k, a);
                        km.names.insert(a, s.to_string());
                    }
                }
            }
        }
        km
    }
    pub fn get(&self, k: Key) -> Option<Action> {
        self.map.get(&k).copied()
    }
    pub fn name(&self, a: Action) -> &str {
        self.names.get(&a).map_or("", |s| s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_has_everything_once() {
        use Action::*;
        let mut skip = vec![Palette, Commands, Tab1, Tab2, Tab3, Tab4, Tab5, Tab6, Tab7, Tab8, Tab9];
        skip.extend([Themes, Fonts, TwoRows, SearchEngine, Startup, Setup, ProfileAsk, Config]);
        for a in Action::ALL {
            let n = GROUPS.iter().flat_map(|g| g.2).filter(|b| *b == a).count();
            assert_eq!(n, usize::from(!skip.contains(a)), "{a:?}");
        }
    }

    #[test]
    fn defaults_are_valid_and_unique() {
        let km = KeyMap::new(&BTreeMap::new());
        assert!(km.errors.is_empty(), "{:?}", km.errors);
        let bound = Action::ALL.iter().filter(|a| !a.default_key().is_empty()).count();
        assert_eq!(km.map.len(), bound);
        assert_eq!(km.get((CTRL, 0xDC)), Some(Action::SplitRight));
        assert_eq!(km.get((CTRL | SHIFT, 0x09)), Some(Action::TabPrev));
        assert_eq!(km.get((0, 0x7A)), Some(Action::Fullscreen));
    }

    #[test]
    fn user_keys_win() {
        let mut u = BTreeMap::new();
        u.insert("links".into(), "Ctrl+K".into());
        u.insert("sidebar".into(), "Ctrl+B".into());
        u.insert("history".into(), "".into());
        u.insert("nope".into(), "Ctrl+Q".into());
        u.insert("reload".into(), "a".into());
        let km = KeyMap::new(&u);
        assert_eq!(km.get((CTRL, b'K' as u16)), Some(Action::Links));
        assert_eq!(km.name(Action::Palette), "");
        assert_eq!(km.name(Action::History), "");
        assert_eq!(km.errors.len(), 2);
    }
}
