//! Platform glue: logging, storage paths, bundled assets, safe-area insets.

use std::path::PathBuf;

#[cfg(target_os = "android")]
mod imp {
    use std::path::PathBuf;
    use std::sync::RwLock;

    use android_activity::AndroidApp;

    /// The current activity's app handle. Replaced on every `android_main`
    /// because the system may recreate the activity inside the same process.
    static APP: RwLock<Option<AndroidApp>> = RwLock::new(None);

    pub fn set_app(app: AndroidApp) {
        *APP.write().unwrap() = Some(app);
    }

    fn app() -> Option<AndroidApp> {
        APP.read().unwrap().clone()
    }

    pub fn init_logging() {
        android_logger::init_once(
            android_logger::Config::default()
                .with_max_level(log::LevelFilter::Info)
                .with_tag("Tidemark"),
        );
        std::panic::set_hook(Box::new(|info| {
            log::error!("PANIC: {info}");
        }));
    }

    pub fn data_dir() -> PathBuf {
        app()
            .and_then(|a| a.internal_data_path())
            .unwrap_or_else(|| PathBuf::from("/data/local/tmp/tidemark"))
    }

    pub fn load_asset(name: &str) -> Result<Vec<u8>, String> {
        use std::io::Read;
        let app = app().ok_or("no app")?;
        let cname = std::ffi::CString::new(name).map_err(|e| e.to_string())?;
        let mut asset = app
            .asset_manager()
            .open(&cname)
            .ok_or_else(|| format!("asset {name} not found"))?;
        let mut v = Vec::new();
        asset.read_to_end(&mut v).map_err(|e| e.to_string())?;
        Ok(v)
    }

    /// Back on the main menu: send the task to the background like Home.
    pub fn leave() {
        if let Err(e) = move_task_to_back() {
            log::warn!("moveTaskToBack: {e}");
        }
    }

    /// Run `f` with a JNI env and the Activity object; clears any pending
    /// Java exception so a failed call can never abort the process.
    fn with_activity<T>(
        f: impl FnOnce(&mut jni::JNIEnv, &jni::objects::JObject) -> Result<T, jni::errors::Error>,
    ) -> Result<T, String> {
        let app = app().ok_or("no app")?;
        // SAFETY: android-activity guarantees valid JavaVM / Activity pointers for the app's lifetime.
        let vm =
            unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) }.map_err(|e| e.to_string())?;
        let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
        let activity = unsafe { jni::objects::JObject::from_raw(app.activity_as_ptr().cast()) };
        let r = f(&mut env, &activity);
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
        r.map_err(|e| e.to_string())
    }

    fn move_task_to_back() -> Result<(), String> {
        with_activity(|env, activity| {
            env.call_method(
                activity,
                "moveTaskToBack",
                "(Z)Z",
                &[jni::objects::JValue::Bool(1)],
            )?;
            Ok(())
        })
    }

    /// System bar and display cutout insets in physical px: top, right, bottom, left.
    pub fn insets_px() -> [f32; 4] {
        match with_activity(insets_jni) {
            Ok(v) => v,
            Err(e) => {
                log::warn!("insets: {e}");
                [0.0; 4]
            }
        }
    }

    fn insets_jni(
        env: &mut jni::JNIEnv,
        activity: &jni::objects::JObject,
    ) -> Result<[f32; 4], jni::errors::Error> {
        let window = env
            .call_method(activity, "getWindow", "()Landroid/view/Window;", &[])?
            .l()?;
        let decor = env
            .call_method(&window, "getDecorView", "()Landroid/view/View;", &[])?
            .l()?;
        let insets = env
            .call_method(
                &decor,
                "getRootWindowInsets",
                "()Landroid/view/WindowInsets;",
                &[],
            )?
            .l()?;
        if insets.is_null() {
            return Ok([0.0; 4]);
        }
        let mut v = [0.0f32; 4];
        for (i, m) in [
            "getSystemWindowInsetTop",
            "getSystemWindowInsetRight",
            "getSystemWindowInsetBottom",
            "getSystemWindowInsetLeft",
        ]
        .iter()
        .enumerate()
        {
            v[i] = env.call_method(&insets, m, "()I", &[])?.i()? as f32;
        }
        let sdk = env
            .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
            .i()?;
        if sdk >= 28 {
            let cut = env
                .call_method(
                    &insets,
                    "getDisplayCutout",
                    "()Landroid/view/DisplayCutout;",
                    &[],
                )?
                .l()?;
            if !cut.is_null() {
                for (i, m) in [
                    "getSafeInsetTop",
                    "getSafeInsetRight",
                    "getSafeInsetBottom",
                    "getSafeInsetLeft",
                ]
                .iter()
                .enumerate()
                {
                    v[i] = v[i].max(env.call_method(&cut, m, "()I", &[])?.i()? as f32);
                }
            }
        }
        Ok(v)
    }
}

#[cfg(not(target_os = "android"))]
mod imp {
    use std::path::PathBuf;

    pub fn init_logging() {
        let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
            .try_init();
    }

    pub fn data_dir() -> PathBuf {
        std::env::var_os("TIDEMARK_DATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("tidemark-user"))
    }

    pub fn load_asset(name: &str) -> Result<Vec<u8>, String> {
        let mut candidates = Vec::new();
        if let Some(dir) = std::env::var_os("TIDEMARK_ASSETS") {
            candidates.push(PathBuf::from(dir).join(name));
        }
        let mut dir = std::env::current_dir().ok();
        while let Some(d) = dir {
            candidates.push(d.join("assets").join(name));
            dir = d.parent().map(|p| p.to_path_buf());
        }
        candidates.push(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets")
                .join(name),
        );
        for c in &candidates {
            if let Ok(b) = std::fs::read(c) {
                return Ok(b);
            }
        }
        Err(format!("{name} not found (run tidemark-data first)"))
    }

    /// Desktop testing can simulate a notch with TIDEMARK_INSETS="top,right,bottom,left" (physical px).
    pub fn insets_px() -> [f32; 4] {
        std::env::var("TIDEMARK_INSETS")
            .ok()
            .and_then(|s| {
                let v: Vec<f32> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
            })
            .unwrap_or([0.0; 4])
    }
}

pub use imp::*;

/// Write a file atomically (temp file + rename), creating the directory.
pub fn write_atomic(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)
}

pub fn user_file(name: &str) -> PathBuf {
    data_dir().join(name)
}
