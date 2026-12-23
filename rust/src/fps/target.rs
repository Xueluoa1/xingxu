use crate::{config::list, taskbar::process_path};
use serde_json::Value;
use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    sync::Arc,
};
use windows_sys::Win32::{
    Foundation::WAIT_TIMEOUT,
    System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
    UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
};

#[derive(Clone)]
pub(super) struct Target {
    pub pid: u32,
    pub path: PathBuf,
    lease: Arc<OwnedHandle>,
}

impl Target {
    pub fn open(pid: u32) -> Option<Self> {
        let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        if handle.is_null() {
            return None;
        }
        let lease = Arc::new(unsafe { OwnedHandle::from_raw_handle(handle) });
        Some(Self {
            pid,
            path: process_path(pid)?,
            lease,
        })
    }
    pub fn alive(&self) -> bool {
        unsafe { WaitForSingleObject(self.lease.as_raw_handle(), 0) == WAIT_TIMEOUT }
    }
    pub fn name(&self) -> String {
        self.path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
}

#[derive(Default)]
pub(super) struct Demand {
    pub game: bool,
    pub front: bool,
}

impl Demand {
    pub fn from_settings(s: &Value, page: bool, paused: bool) -> Self {
        let mut demand = Self {
            game: page
                || s["settings"]["fpsRecord"] == true
                || s["on"]["island"] == true
                    && (s["island"]["fullscreen"] == "mini"
                        || list(&s["island"]["contents"]).iter().any(|c| c == "fps")),
            front: false,
        };
        if s["on"]["widgets"] == true {
            for w in list(&s["widgets"]) {
                if w["type"] != "fps" || w["vis"] == false || paused && w["top"] != true {
                    continue;
                }
                match w["fpsMode"].as_str() {
                    Some("foreground") => demand.front = true,
                    Some("display") => (),
                    _ => demand.game = true,
                }
            }
        }
        demand
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Game,
    App,
    Shell,
}

pub(super) fn classify(path: &Path, class: &str) -> Kind {
    let name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    const SHELL: &str = "xingxu 星叙 electron explorer dwm csrss sihost taskhostw applicationframehost lockapp searchapp searchhost searchui startmenuexperiencehost shellexperiencehost textinputhost systemsettings translucenttb presentmon wallpaper wallpaper32 wallpaper64 wallpaperengine webwallpaper32 ui32 gamebar gamebarftserver gamebarpresencewriter consent";
    const APPS: &str = "chrome msedge msedgewebview2 firefox brave opera vivaldi browser 360chrome 360se qqbrowser sogouexplorer quark doubao
        qq qqmusic qqnt wechat weixin teams ms-teams discord telegram slack dingtalk feishu lark tim wechatappex wemeetapp zoom
        winword excel powerpnt outlook onenote wps et wpp code codex chatgpt cursor antigravity cockpit-tools devenv idea64 notepad notepad++ typora obsidian notion
        cloudmusic kugou kwmusic soda qishui lx-music-desktop yesplaymusic spotify itunes applemusic foobar2000 aimp
        mpv vlc potplayermini potplayermini64 potplayer potplayer64 mpc-hc mpc-hc64 bilibili douyin obs64 snipaste pixpin sharex bandicam
        aida64 hwinfo hwinfo64 cpuz gpuz msiafterburner rtss capframex steam steamwebhelper steamservice epicgameslauncher unrealcefsubprocess battle.net agent riotclientservices riotclientux riotclientuxrender wegame tgp_daemon rail
        eadesktop eabackgroundservice upc galaxyclient hyp uu uu_ball leigod qiyou akspeedy everything listary rustyfiles utools 7zfm winrar bandizip nanazip 拾链下载器 qbittorrent thunder baidunetdisk aliyundrive idman taskmgr powershell pwsh windowsterminal cmd conhost wt mintty";
    if crate::native::shell_surface(class) || SHELL.split_ascii_whitespace().any(|v| v == name)
    {
        Kind::Shell
    } else if name == "code - insiders" || APPS.split_ascii_whitespace().any(|v| v == name) {
        Kind::App
    } else {
        Kind::Game
    }
}

#[test]
fn desktop_utilities_do_not_start_automatic_game_capture() {
    assert!(classify(Path::new("rustyfiles.exe"), "") == Kind::App);
    assert!(classify(Path::new("拾链下载器.exe"), "Chrome_WidgetWin_1") == Kind::App);
    assert!(classify(Path::new("Cockpit-Tools.exe"), "Tauri Window") == Kind::App);
    assert!(classify(Path::new("Cockpit-ToolsGame.exe"), "UnityWndClass") == Kind::Game);
    assert!(classify(Path::new("拾链下载器Game.exe"), "UnityWndClass") == Kind::Game);
}

#[test]
fn antigravity_editor_does_not_start_game_capture() {
    assert!(classify(Path::new(r"C:\Apps\Antigravity.exe"), "Chrome_WidgetWin_1") == Kind::App);
    assert!(classify(Path::new("AntigravityGame.exe"), "UnityWndClass") == Kind::Game);
}

#[test]
fn chat_client_is_not_a_game_but_remains_eligible_for_foreground_fps(){
    assert!(classify(Path::new(r"C:\Apps\ChatGPT.exe"),"Chrome_WidgetWin_1")==Kind::App);
    assert!(classify(Path::new("ChatGPTGame.exe"),"UnrealWindow")==Kind::Game);
    let settings=serde_json::json!({"on":{"widgets":true},"widgets":[{"type":"fps","vis":true,"fpsMode":"foreground"}]});
    assert!(Demand::from_settings(&settings,false,false).front);
}

pub(super) fn foreground() -> Option<(Target, Kind)> {
    let mut pid = 0;
    let window = unsafe { GetForegroundWindow() };
    unsafe { GetWindowThreadProcessId(window, &mut pid); }
    if pid == 0 || pid == std::process::id() {
        return None;
    }
    let class = crate::native::foreground_app_class(window)?;
    let target = Target::open(pid)?;
    let kind = classify(&target.path, &class);
    (kind != Kind::Shell).then_some((target, kind))
}
