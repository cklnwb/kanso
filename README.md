# Kanso

A simple, keyboard-friendly browser for Windows. Pages are drawn by WebView2 (Chromium); everything else is written in Rust and Win32. The window is available in English, Japanese and Simplified Chinese.

![Kanso](docs/screenshot.png)

> This is an early version (v0.3) made by one person. Keep a browser you trust for important things.

- Program: `kanso.exe` (a single file)
- Settings, bookmarks, history and last tabs: `%APPDATA%\kanso`
- Cookies and cache: `%LOCALAPPDATA%\kanso`

## Install

1. Download `kanso.exe` from the [latest release](https://github.com/cklnwb/kanso/releases/latest) and put it in any folder you can write to
2. Double-click it. It is tested on Windows 11 (64-bit)

The program has no code-signing certificate, so Windows may say "Windows protected your PC" the first time.

Kanso needs Microsoft WebView2. Windows 11 includes it. If it is missing, for example on Windows 10, it has to be installed separately even if you have Edge. Kanso shows a link to it, or get it from [Microsoft](https://developer.microsoft.com/microsoft-edge/webview2/) and press `Ctrl+R`.

## First start

The first start asks for the language, whether to make Kanso the default browser, the theme, search engine, address bar position, bookmarks bar, what opens at startup, the profile picker and the ad blocker. Press `Esc` to start without changing anything.

You can change all of it later in Settings. To see the setup again, press Run again under Settings > Other, close all Kanso windows and start again.

## Before you use it

- **Updates**: new versions of Kanso install themselves (see Updates). Microsoft updates WebView2
- **Passwords**: importing and saving passwords is experimental and has not been reviewed by a security expert
- **Memory figure**: the number at the top right counts what is in RAM now. It gets smaller when unused memory is handed to Windows, and does not include that part
- **Ad blocker**: on the first start, Kanso downloads uBlock Origin Lite from the Chrome Web Store unless you choose not to

## Updates

Kanso looks for a new version on GitHub shortly after it starts and every 6 hours after that. If there is one, it downloads it and replaces `kanso.exe`. The new version is used the next time you open Kanso; it never closes while you are using it. A Windows notification tells you when a new version has been installed.

- After an update, Kanso shows what is new once. To see it again, use Settings > Other > What's New
- To turn this off, use Settings > Other > Automatic updates. Check on the same page looks right away
- Only versions that are newer and signed by the author are installed. No information about you is sent
- The previous version stays in the same folder as `kanso-before-update.exe`. If a new version causes trouble, turn automatic updates off and use that file
- Updates cannot be installed if `kanso.exe` is in a folder you cannot write to, such as `Program Files`

## The window

From the left, the top row has the home button, back and forward (only when they can be used), the tabs, the address bar and the buttons. The number next to the address bar is the RAM used by all of Kanso. The "…" button opens the menu.

- To put the address bar and buttons below the tabs, use Settings > Appearance > Address bar position. The reload button then moves from the tabs to the left end of that row. The bookmarks bar can be shown with either layout
- Press the home button or `Ctrl+T` for the home page, then just type to search or enter a URL. It opens in a new tab. Home itself is always there and takes no space among the tabs, and its address bar is in the page instead of the top row
- Select text on a page and right-click it to search for it in a new tab or to translate it
- `Ctrl+N` opens a new window. `Ctrl+Shift+N` opens a private window, marked in purple: history, searches, tabs and the download list are not saved, and sign-ins and cookies are deleted when all private windows are closed. Downloaded files and new bookmarks stay. Extensions and the ad blocker do not work in private windows
- Tabs cannot be dragged between normal and private windows. Links from other apps always open in a normal window
- Right-click a tab to reload it, pin it, put it in a group, close it or close the others
- Pinned tabs show only their icon next to the home button. They stay out of "Close other tabs" and come back at every start, even when only the home page is set to open
- Tab groups have a name and a color. Click the name to hide or show the group's tabs (the tab you are viewing stays), and right-click it to rename it, change the color, ungroup or close it. Dragging a tab in between a group's tabs adds it to the group. A tab moved to another window leaves its group
- Drag tabs to reorder them. Close them with the "×", a middle click or `Alt`+click. Closing the tab you are viewing shows the loaded tab you used last, or the home page if every other tab is unloaded
- Drag a tab out of the row to give it its own window, or drop it on the tabs of another window of the same profile. The page is not reloaded, so videos and unfinished text carry on
- Closing one of several windows closes its tabs. `Ctrl+Shift+T` in another window brings them back
- `F11` full screen also hides the tabs and the address bar

## Translation

- Select text on a page, right-click it and choose Translate. The result opens in a small window
- `Ctrl+Shift+X`, or right-clicking an empty part of a page, translates the whole page. Do the same again to show the original. The tab stays translated while you move around the same site
- The language is the one Kanso is shown in. Selected text that is already in that language is translated into English
- **Text is sent to Google.** Kanso uses the free address of Google Translate, only for text or pages you choose to translate, and sends no cookies or page address. This also applies to private windows. The address is not an official service for apps, so it may refuse requests or stop working
- Text inside images, embedded frames, text boxes and code is not translated

## Default browser

Choose Yes on the first start, or press Choose under Settings > General > Default browser. Windows opens its own settings; choose Kanso there. Windows does not let programs change this by themselves. After that, links from other programs open in the Kanso window that is already open, or in the profile picker if none is.

If you delete Kanso, choose another default browser first.

## Unencrypted sites

For an `http://` address, Kanso first tries the same site over `https://`. If that does not work, it shows a warning before opening the page.

- `Enter` or Back returns to the previous page. `Ctrl+Enter` or Open anyway continues
- A site you have opened is not warned about again until Kanso closes. An open lock stays in the address bar. A closed lock means the site is encrypted
- Your own computer and devices on your network, such as a router, are not warned about
- To turn the warning off, use Settings > Privacy and security

## Palette

Open it with `Ctrl+K` and type to narrow the list. Start with a symbol to search only one kind.

| Symbol | Searches |
|---|---|
| `>` | Commands |
| `@` | Tabs |
| `*` | Bookmarks |
| `!` | History |
| `#` | Links, buttons and fields on the page |

`Enter` opens, `Ctrl+Enter` opens in a new tab, `Alt+Enter` opens in a split on the right, and `Ctrl+Delete` removes the selected tab, bookmark or history entry.

## Profiles

Switch with `Ctrl+Shift+M` or the round button at the top right. There is one profile, "1", at first. Create "2" from the list, or type another name before creating it.

- Sign-ins, history, bookmarks and last tabs are separate for each profile
- Each profile has its own window, and they can be open at the same time
- `config.toml` is shared
- At startup, Kanso asks which profile to open. Click one, or use the number keys, or the arrow keys and `Enter`. `kanso.exe --profile p1` opens a profile directly (the ids are in `%APPDATA%\kanso\profiles.json`)
- With two or more profiles, each has its own taskbar icon with a colored number
- To skip the picker, clear the checkbox at the bottom of it. To bring it back, use Settings > General > Choose a profile on startup

## Memory

The number at the top right covers all open profiles.

- About 8 seconds after a page loads, Kanso asks it to clean up data it no longer needs (later if something is playing)
- Hidden tabs, and windows that are minimized or completely covered, are suspended after 30 seconds
- Above 100 MB in total, memory that has not been used for a while is handed back to Windows while you are not using Kanso. Windows compresses it or writes it to disk, and brings it back when needed, which can cause a short wait
- Above 300 MB, counted before handing memory back, hidden tabs are unloaded, oldest first, until the total fits. They reload when you view them again
- Hidden tabs are unloaded after 15 minutes in any case
- Tabs that are playing, loading or downloading, and sites listed under `keep`, are left alone. Right-click a tab or a group name and choose Never unload to keep that tab or the whole group in memory. It can still be suspended. Pages with unfinished text are not unloaded, but text inside embedded frames cannot be detected
- A YouTube video in a new, unloaded or restored tab stays paused until you press play. Videos you choose after that in the same tab play as usual
- Theater mode on YouTube is remembered after Kanso is closed
- An unloaded tab returns to where you were reading, but loses its back history. The position can be off on pages where only a part scrolls or whose content changes
- Just after loading, while in use, or on heavy pages, Kanso uses more than 100 MB

The amounts and times can be changed under Settings > Memory.

## YouTube video-only view

On a YouTube video, a play mark appears to the left of the star in the address bar. Press it, or `Ctrl+Shift+Y`, to switch to a light view with only the video, from where you were. Press it again to go back.

- Recommendations, comments and the description are not shown. Age-restricted videos and videos that do not allow embedding cannot be played this way
- Switching clears the tab's back history
- History, bookmarks and Copy URL use the normal address of the video

## Settings

Open with `Ctrl+,` or from the "…" menu. Changes apply and are saved at once.

- Type in the box at the top left to find a setting
- `↑` `↓` move between items, `←` `→` change a value, `Enter` presses a button, `Tab` goes to the next section and `Esc` closes
- Values are also written to `config.toml`; other lines and comments in it are kept. Things that are not in the window, such as shortcuts, are set in that file

### Language

English, 日本語 or 简体中文, under Settings > Appearance. At first Kanso follows the language of Windows.

### Themes

Choose Ink, Indigo, Forest, Sakura or White under Settings > Appearance.

- Create a theme makes your own from a background, a text and an accent color. You can change or delete it later. Your themes are kept in `%APPDATA%\kanso\themes.json`
- The theme is saved per profile, so each profile can have its own color
- With a light theme, sites are told that you prefer light colors. Whether they change is up to the site

### Font

Font under Settings > Appearance opens a list. `↑` `↓` show each font right away, `Enter` keeps it and `Esc` goes back. Only the Kanso window changes, not the pages.

### Search engine

Google, Yahoo! JAPAN, Bing, DuckDuckGo, Brave Search or Startpage. To use another one, write its address in `config.toml` as `search`, with `%s` where the words go, and reopen Kanso.

### Many tabs

Under Settings > Appearance > Tab layout, choose what happens when the row is full: shrink all tabs together down to icons, keep their full width and scroll with the arrows or the mouse wheel, keep their full width and put the rest in a list, or shrink them and show the name and "×" under the tab you point at.

### Home page

Under Settings > General, choose the sites it shows: often visited, bookmarks or none. The shortcut list at the bottom right can be turned off. Click a site to open it, always in a new tab.

### Startup

The home page, the last tabs and the home page, or only the last tabs. Saved per profile.

## Downloads

The down arrow or `Ctrl+J` opens the list. `Enter` opens a file, `Ctrl+Enter` shows it in its folder, and `Ctrl+Delete` removes it from the list without deleting the file. A download that starts over after a lost connection stays on one line.

If closing a window or tab would stop a download, Kanso asks first. It does not ask while another loaded tab keeps the download going.

### HyperDownload

If [HyperDownload](https://github.com/gelenmedya/hyperdownload) is installed (it is an add-on of rustyfiles), Kanso sends downloads to it and starts it when needed. The page address, browser name and the site's cookies go with the link, so downloads that need a sign-in work. They are sent only to HyperDownload on this PC.

Kanso keeps its own download on hold until HyperDownload has reached the file and the size matches. Otherwise Kanso downloads the file itself. These always stay in Kanso:

- Files made by the page (`blob:` and `data:`)
- Downloads that answer a submitted form
- Downloads in private windows, because HyperDownload keeps a list

## Extensions

Open with the puzzle button or `Ctrl+Shift+E`. Find extensions in the Chrome Web Store and press Add to Kanso on their page. Extensions already in your Chrome or Edge are listed too and can be copied. `Ctrl+Delete` removes one.

- Pinned extensions appear next to the puzzle button. Right-click an icon to unpin it
- Extensions are added per profile
- Extension pages open in a tab. Buttons that act on "the current page" may not work
- They are not updated automatically. To update one, press Add to Kanso on its store page again
- Side panels, and extensions that need another program, do not work

### Ad blocker

Kanso adds uBlock Origin Lite from the Chrome Web Store on the first start. It makes pages with many ads lighter.

- Turn it on or off under Settings > Extensions
- It is renewed at startup about every two weeks
- It is added per profile, and not to profiles where you have added another ad blocker
- If a page looks wrong, turn it off and try again

## Bookmarks

`Ctrl+Shift+B` or the star button shows or hides the toolbar below the address bar.

- Click to open, or `Ctrl`+click or middle-click to open in a new tab
- Folders open below the toolbar. What does not fit is under "»" at the right end
- Drag to reorder. Drop on the middle of a folder to put a bookmark in it. Inside an open folder, bookmarks and folders can be dragged too: to another place, into another folder or out to the toolbar
- Right-click to rename, edit the link, delete or create a folder. This also works on bookmarks inside an open folder, where you can move them out of it
- Deleting a folder deletes what is in it
- `Ctrl+Shift+O` opens the bookmark manager, with folders on the left and their contents on the right
  - Drag to reorder or to move to a folder. `Alt+Up` and `Alt+Down` also move the selection
  - Select several with `Ctrl`+click, `Shift`+click or `Ctrl+A` to move, delete or put them in a new folder together
  - Edit the name and link at the bottom, or press `F2`. Type to search all folders
  - Delete does not ask first. `Ctrl+Z` undoes changes until the manager is closed
- Site icons are fetched directly from each site when the toolbar is first shown, then kept

## Importing passwords and bookmarks

Saving passwords is experimental.

1. Export from your other browser: passwords as CSV, bookmarks as HTML
2. Press Choose file under Settings > Privacy and security > Import passwords and bookmarks. For bookmarks only, use Bookmarks and history > Import bookmarks in the … menu
3. Delete the password CSV afterwards, because anyone can read it

On a sign-in page, press `Ctrl+Shift+L` or the key in the address bar to fill in the password. Kanso never fills in or submits by itself.

- They are imported into the current profile only, into `passwords.dat`, encrypted so that only the same Windows user on the same PC can read it
- A password is only offered when the site address matches exactly, except for `www.`
- Sign-in forms inside embedded frames cannot be filled in
- Cookies and history cannot be imported

## Shortcuts

To change one, write `name = "key"` under `[keys]` in `config.toml`.

| Action | Key | Name |
|---|---|---|
| Open the palette | `Ctrl+K` | `palette` |
| Choose a command | `Ctrl+Shift+P` | `commands` |
| Open a URL or search | `Ctrl+L` | `open` |
| Choose a link on the page | `Ctrl+G` | `links` |
| Open home | `Ctrl+T` | `tab_new` |
| New window | `Ctrl+N` | `window_new` |
| New private window | `Ctrl+Shift+N` | `window_secret` |
| Import passwords and bookmarks | None | `import` |
| Open settings | `Ctrl+,` | `settings` |
| Change theme (colors) | None | `themes` |
| Change font | None | `fonts` |
| Move the address bar beside or below the tabs | None | `two_rows` |
| Choose the search engine | None | `search_engine` |
| Show the first-run setup at the next start | None | `setup` |
| Choose what opens at startup | None | `startup` |
| Open or add extensions | `Ctrl+Shift+E` | `extensions` |
| Turn the ad blocker on or off | None | `ad_block` |
| Close tab | `Ctrl+W` | `tab_close` |
| Reopen closed tab | `Ctrl+Shift+T` | `tab_reopen` |
| Next tab | `Ctrl+Tab` | `tab_next` |
| Previous tab | `Ctrl+Shift+Tab` | `tab_prev` |
| Search tabs | `Ctrl+Shift+A` | `tabs` |
| Keep this site in memory, or stop keeping it | None | `tab_keep` |
| Pin or unpin tab | None | `tab_pin` |
| Put the tab in a new group | None | `tab_group` |
| Go to tab 1 | `Ctrl+1` | `tab_1` |
| Go to tab 2 | `Ctrl+2` | `tab_2` |
| Go to tab 3 | `Ctrl+3` | `tab_3` |
| Go to tab 4 | `Ctrl+4` | `tab_4` |
| Go to tab 5 | `Ctrl+5` | `tab_5` |
| Go to tab 6 | `Ctrl+6` | `tab_6` |
| Go to tab 7 | `Ctrl+7` | `tab_7` |
| Go to tab 8 | `Ctrl+8` | `tab_8` |
| Go to the last tab | `Ctrl+9` | `tab_9` |
| Split right | `Ctrl+\` | `split_right` |
| Split down | `Ctrl+Shift+\` | `split_down` |
| Close pane (keep the tab) | `Ctrl+Shift+W` | `pane_close` |
| Go to the pane on the left | `Alt+H` | `focus_left` |
| Go to the pane below | `Alt+J` | `focus_down` |
| Go to the pane above | `Alt+K` | `focus_up` |
| Go to the pane on the right | `Alt+L` | `focus_right` |
| Move the divider left | `Alt+Shift+H` | `resize_left` |
| Move the divider down | `Alt+Shift+J` | `resize_down` |
| Move the divider up | `Alt+Shift+K` | `resize_up` |
| Move the divider right | `Alt+Shift+L` | `resize_right` |
| Go back | `Alt+Left` | `back` |
| Go forward | `Alt+Right` | `forward` |
| Reload | `Ctrl+R` | `reload` |
| Switch YouTube video-only view on or off | `Ctrl+Shift+Y` | `video_only` |
| Add or remove bookmark | `Ctrl+D` | `bookmark_toggle` |
| Show or hide the bookmarks bar | `Ctrl+Shift+B` | `bookmark_bar` |
| Search bookmarks | None | `bookmarks` |
| Manage bookmarks | `Ctrl+Shift+O` | `bookmark_manage` |
| Import bookmarks | None | `bookmark_import` |
| Search history | `Ctrl+H` | `history` |
| Show downloads | `Ctrl+J` | `downloads` |
| Clear all browsing history | None | `history_clear` |
| Show or skip the profile picker at startup | None | `profile_ask` |
| Switch or create a profile | `Ctrl+Shift+M` | `profiles` |
| Fill in a saved password | `Ctrl+Shift+L` | `password_fill` |
| Delete all imported passwords | None | `passwords_clear` |
| Translate page, or show the original | `Ctrl+Shift+X` | `translate_page` |
| Translate selected text | None | `translate_text` |
| Copy URL | `Ctrl+Shift+C` | `copy_url` |
| Open in the default browser | None | `open_external` |
| Toggle full screen | `F11` | `fullscreen` |
| Unload all hidden tabs to free memory | None | `free_memory` |
| Open the settings file | None | `config` |
| Open developer tools | None | `devtools` |

Find on page (`Ctrl+F`), zoom (`Ctrl++` / `Ctrl+-`), print (`Ctrl+P`) and developer tools (`F12`) are part of WebView2.

## Build

```
cargo build --release
```

This creates `target\release\kanso.exe`. The Visual C++ runtime is built in through `.cargo/config.toml`. Run the tests with `cargo test`. `tools/release.ps1` creates the signed files for a release.

## Source files

| File | Role |
|---|---|
| `src/app.rs` | Main window: tabs, panes, memory |
| `src/menu.rs` | The "…" menu |
| `src/palette.rs` | Command palette |
| `src/web.rs` | Starting WebView2 and its events |
| `src/settings.rs` | Settings window |
| `src/shelf.rs` | Bookmark manager |
| `src/drawer.rs` | Open folders of the bookmarks bar |
| `src/setup.rs` | First-run setup |
| `src/picker.rs` | Profile picker |
| `src/lang.rs` | Languages |
| `src/theme.rs` | Themes |
| `src/maker.rs` | Window for making a theme |
| `src/browser.rs` | Registering as a browser in Windows |
| `src/update.rs` | Automatic updates |
| `src/taskbar.rs` | Profile mark on the taskbar icon |
| `src/video.rs` | YouTube video-only view |
| `src/webstore.rs` | Downloading from the Chrome Web Store |
| `src/ext.rs` | Finding and copying extensions |
| `src/books.rs` | Bookmark folders and import |
| `src/favicon.rs` | Site icons for bookmarks |
| `src/vault.rs` | Saved passwords and reading import files |
| `src/ui.rs` | Drawing, colors, fonts |
| `src/icons.rs` | Button icons |
| `src/address.rs` | Address bar input |
| `src/downloads.rs` | Download list |
| `src/hyper.rs` | Sending downloads to HyperDownload |
| `src/notify.rs` | Windows notifications |
| `src/translate.rs`, `src/translate*.js` | Translating text and pages |
| `src/layout.rs` | Split layout |
| `src/secure.rs` | Unencrypted sites |
| `src/search.rs` | Telling URLs from searches, filtering |
| `src/keys.rs` | Actions and shortcuts |
| `src/store.rs` | Settings, bookmarks, history, session |

## License

[MIT](LICENSE). Licenses of the software Kanso uses are in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
