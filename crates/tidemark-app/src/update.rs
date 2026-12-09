//! Self-update from GitHub releases.
//!
//! On start the app downloads `version.json` from the latest release; if its
//! build number is newer than ours, a card offers "Обновить" / "Позже".
//! "Обновить" downloads the APK into the app cache and opens the system
//! installer. The new APK has the same package name and signing key, so it
//! installs over the old one and all app data (saves, maps, settings) stays.

use std::sync::mpsc::{channel, Receiver, Sender};

use serde::Deserialize;

/// `version.json` published next to the APK in every release.
pub const MANIFEST_URL: &str =
    "https://github.com/Spamerovith/tidemark/releases/latest/download/version.json";

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub version_code: u32,
    pub version_name: String,
    pub apk: String,
    #[serde(default)]
    pub notes: String,
}

/// Build number of this binary (0 for local builds without one).
pub fn current_code() -> u32 {
    option_env!("TIDEMARK_VERSION_CODE")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

pub fn parse_manifest(text: &str) -> Option<Manifest> {
    let m: Manifest = serde_json::from_str(text).ok()?;
    (m.apk.starts_with("https://") && m.version_code > 0).then_some(m)
}

#[derive(Debug)]
pub enum Msg {
    Available(Manifest),
    UpToDate,
    Progress(u64, i64),
    Downloaded(String),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Idle,
    Checking,
    Available(Manifest),
    Downloading {
        manifest: Manifest,
        done: u64,
        total: i64,
    },
    /// Downloaded; waiting for the installer (or for the install permission).
    Ready {
        manifest: Manifest,
        path: String,
    },
    Failed(Manifest),
}

pub struct Updater {
    pub state: State,
    /// "Позже" was pressed in this run.
    pub dismissed: bool,
    rx: Option<Receiver<Msg>>,
}

impl Default for Updater {
    fn default() -> Self {
        Updater {
            state: State::Idle,
            dismissed: false,
            rx: None,
        }
    }
}

impl Updater {
    pub fn manifest(&self) -> Option<&Manifest> {
        match &self.state {
            State::Available(m) | State::Failed(m) => Some(m),
            State::Downloading { manifest, .. } | State::Ready { manifest, .. } => Some(manifest),
            _ => None,
        }
    }

    pub fn busy(&self) -> bool {
        matches!(self.state, State::Checking | State::Downloading { .. })
    }

    /// Check for a newer release in the background (Android only).
    pub fn start_check(&mut self) {
        if !backend::SUPPORTED || self.state != State::Idle {
            return;
        }
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.state = State::Checking;
        std::thread::spawn(move || {
            // APKs of updates that are already installed are no longer needed
            if let Some(dir) = backend::updates_dir() {
                if let Ok(rd) = std::fs::read_dir(&dir) {
                    for e in rd.flatten() {
                        let _ = std::fs::remove_file(e.path());
                    }
                }
            }
            let msg = match backend::fetch_text(MANIFEST_URL)
                .as_deref()
                .and_then(parse_manifest)
            {
                Some(m) if m.version_code > current_code() => Msg::Available(m),
                Some(_) => Msg::UpToDate,
                None => Msg::Failed("нет связи с GitHub".into()),
            };
            send(&tx, msg);
        });
    }

    /// Download the APK of the available release.
    pub fn start_download(&mut self) {
        let m = match &self.state {
            State::Available(m) | State::Failed(m) => m.clone(),
            _ => return,
        };
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.state = State::Downloading {
            manifest: m.clone(),
            done: 0,
            total: -1,
        };
        std::thread::spawn(move || {
            let Some(dir) = backend::updates_dir() else {
                send(&tx, Msg::Failed("нет папки для загрузки".into()));
                return;
            };
            let path = format!("{dir}/tidemark-{}.apk", m.version_code);
            let ptx = tx.clone();
            let running = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
            let r2 = running.clone();
            let progress = std::thread::spawn(move || {
                while r2.load(std::sync::atomic::Ordering::Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    if let Some((d, t)) = backend::progress() {
                        send(&ptx, Msg::Progress(d, t));
                    }
                }
            });
            let ok = backend::download(&m.apk, &path);
            running.store(false, std::sync::atomic::Ordering::Relaxed);
            let _ = progress.join();
            send(
                &tx,
                if ok {
                    Msg::Downloaded(path)
                } else {
                    Msg::Failed("загрузка не удалась".into())
                },
            );
        });
    }

    /// Open the system installer. Returns 0 started, 1 permission screen shown, -1 error.
    pub fn install(&self) -> i32 {
        match &self.state {
            State::Ready { path, .. } => backend::install(path),
            _ => -1,
        }
    }

    /// Apply messages from the background thread; returns them for the UI.
    pub fn poll(&mut self) -> Vec<Msg> {
        let Some(rx) = &self.rx else {
            return Vec::new();
        };
        let msgs: Vec<Msg> = rx.try_iter().collect();
        for m in &msgs {
            self.state = match (std::mem::replace(&mut self.state, State::Idle), m) {
                (_, Msg::Available(man)) => State::Available(man.clone()),
                (_, Msg::UpToDate) => State::Idle,
                (State::Downloading { manifest, .. }, Msg::Progress(d, t)) => State::Downloading {
                    manifest,
                    done: *d,
                    total: *t,
                },
                (State::Downloading { manifest, .. }, Msg::Downloaded(p)) => State::Ready {
                    manifest,
                    path: p.clone(),
                },
                (State::Downloading { manifest, .. }, Msg::Failed(e)) => {
                    log::warn!("update: {e}");
                    State::Failed(manifest)
                }
                (State::Checking, Msg::Failed(e)) => {
                    log::info!("update check: {e}");
                    State::Idle
                }
                (s, _) => s,
            };
        }
        msgs
    }
}

fn send(tx: &Sender<Msg>, m: Msg) {
    let _ = tx.send(m);
    backend::wake();
}

#[cfg(target_os = "android")]
mod backend {
    pub const SUPPORTED: bool = true;
    pub use crate::platform::{
        update_download as download, update_fetch_text as fetch_text, update_install as install,
    };
    pub use crate::platform::{update_progress as progress, update_wake as wake, updates_dir};
}

#[cfg(not(target_os = "android"))]
mod backend {
    pub const SUPPORTED: bool = false;
    pub fn fetch_text(_url: &str) -> Option<String> {
        None
    }
    pub fn download(_url: &str, _path: &str) -> bool {
        false
    }
    pub fn progress() -> Option<(u64, i64)> {
        None
    }
    pub fn updates_dir() -> Option<String> {
        None
    }
    pub fn install(_path: &str) -> i32 {
        -1
    }
    pub fn wake() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_parsing() {
        let m = parse_manifest(
            r#"{"versionCode": 12, "versionName": "0.2.12", "apk": "https://github.com/x/y/releases/download/latest/tidemark.apk", "notes": "n"}"#,
        )
        .unwrap();
        assert_eq!(m.version_code, 12);
        assert_eq!(m.version_name, "0.2.12");
        assert!(parse_manifest(
            r#"{"versionCode": 1, "versionName": "a", "apk": "http://insecure"}"#
        )
        .is_none());
        assert!(parse_manifest("not json").is_none());
    }

    #[test]
    fn state_transitions() {
        let m = Manifest {
            version_code: 5,
            version_name: "0.2.5".into(),
            apk: "https://a".into(),
            notes: String::new(),
        };
        let (tx, rx) = channel();
        let mut u = Updater {
            state: State::Downloading {
                manifest: m.clone(),
                done: 0,
                total: -1,
            },
            dismissed: false,
            rx: Some(rx),
        };
        tx.send(Msg::Progress(10, 100)).unwrap();
        u.poll();
        assert_eq!(
            u.state,
            State::Downloading {
                manifest: m.clone(),
                done: 10,
                total: 100
            }
        );
        tx.send(Msg::Downloaded("/x.apk".into())).unwrap();
        u.poll();
        assert_eq!(
            u.state,
            State::Ready {
                manifest: m.clone(),
                path: "/x.apk".into()
            }
        );
        let (tx, rx) = channel();
        u.rx = Some(rx);
        u.state = State::Downloading {
            manifest: m.clone(),
            done: 0,
            total: -1,
        };
        tx.send(Msg::Failed("e".into())).unwrap();
        u.poll();
        assert_eq!(u.state, State::Failed(m));
    }
}
