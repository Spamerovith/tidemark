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

    // ------------------------------------------------------------ self-update (Java helper app.tidemark.Updater)

    fn updater_class<'a>(
        env: &mut jni::JNIEnv<'a>,
        activity: &jni::objects::JObject,
    ) -> Result<jni::objects::JClass<'a>, jni::errors::Error> {
        app_class(env, activity, "app.tidemark.Updater")
    }

    fn app_class<'a>(
        env: &mut jni::JNIEnv<'a>,
        activity: &jni::objects::JObject,
        class: &str,
    ) -> Result<jni::objects::JClass<'a>, jni::errors::Error> {
        // FindClass from a native thread only sees system classes: use the app's class loader.
        let loader = env
            .call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
            .l()?;
        let name = env.new_string(class)?;
        let cls = env
            .call_method(
                &loader,
                "loadClass",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                &[jni::objects::JValue::Object(&name)],
            )?
            .l()?;
        Ok(jni::objects::JClass::from(cls))
    }

    fn jstring_opt(
        env: &mut jni::JNIEnv,
        o: jni::objects::JObject,
    ) -> Result<Option<String>, jni::errors::Error> {
        if o.is_null() {
            return Ok(None);
        }
        let s = jni::objects::JString::from(o);
        let out: String = env.get_string(&s)?.into();
        Ok(Some(out))
    }

    pub fn update_fetch_text(url: &str) -> Option<String> {
        with_activity(|env, act| {
            let cls = updater_class(env, act)?;
            let u = env.new_string(url)?;
            let r = env
                .call_static_method(
                    &cls,
                    "fetchText",
                    "(Ljava/lang/String;)Ljava/lang/String;",
                    &[jni::objects::JValue::Object(&u)],
                )?
                .l()?;
            jstring_opt(env, r)
        })
        .map_err(|e| log::warn!("update fetch: {e}"))
        .ok()
        .flatten()
    }

    pub fn update_download(url: &str, path: &str) -> bool {
        with_activity(|env, act| {
            let cls = updater_class(env, act)?;
            let u = env.new_string(url)?;
            let p = env.new_string(path)?;
            env.call_static_method(
                &cls,
                "download",
                "(Ljava/lang/String;Ljava/lang/String;)Z",
                &[
                    jni::objects::JValue::Object(&u),
                    jni::objects::JValue::Object(&p),
                ],
            )?
            .z()
        })
        .map_err(|e| log::warn!("update download: {e}"))
        .unwrap_or(false)
    }

    pub fn update_progress() -> Option<(u64, i64)> {
        with_activity(|env, act| {
            let cls = updater_class(env, act)?;
            let d = env.call_static_method(&cls, "done", "()J", &[])?.j()?;
            let t = env.call_static_method(&cls, "total", "()J", &[])?.j()?;
            Ok((d.max(0) as u64, t))
        })
        .ok()
    }

    pub fn updates_dir() -> Option<String> {
        with_activity(|env, act| {
            let cls = updater_class(env, act)?;
            let r = env
                .call_static_method(
                    &cls,
                    "updatesDir",
                    "(Landroid/app/Activity;)Ljava/lang/String;",
                    &[jni::objects::JValue::Object(act)],
                )?
                .l()?;
            jstring_opt(env, r)
        })
        .ok()
        .flatten()
    }

    pub fn update_install(path: &str) -> i32 {
        with_activity(|env, act| {
            let cls = updater_class(env, act)?;
            let p = env.new_string(path)?;
            env.call_static_method(
                &cls,
                "install",
                "(Landroid/app/Activity;Ljava/lang/String;)I",
                &[
                    jni::objects::JValue::Object(act),
                    jni::objects::JValue::Object(&p),
                ],
            )?
            .i()
        })
        .map_err(|e| log::warn!("update install: {e}"))
        .unwrap_or(-1)
    }

    // ------------------------------------------------------------ extras (Java helper app.tidemark.Extras)

    const EXTRAS: &str = "app.tidemark.Extras";

    /// Open a text input dialog; the answer arrives through [`take_text`].
    pub fn prompt_text(title: &str, initial: &str) -> bool {
        with_activity(|env, act| {
            let cls = app_class(env, act, EXTRAS)?;
            let t = env.new_string(title)?;
            let i = env.new_string(initial)?;
            env.call_static_method(
                &cls,
                "prompt",
                "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;)V",
                &[
                    jni::objects::JValue::Object(act),
                    jni::objects::JValue::Object(&t),
                    jni::objects::JValue::Object(&i),
                ],
            )?;
            Ok(())
        })
        .map_err(|e| log::warn!("prompt: {e}"))
        .is_ok()
    }

    /// `Some("")` means the dialog was cancelled.
    pub fn take_text() -> Option<String> {
        with_activity(|env, act| {
            let cls = app_class(env, act, EXTRAS)?;
            let r = env
                .call_static_method(&cls, "takeText", "()Ljava/lang/String;", &[])?
                .l()?;
            jstring_opt(env, r)
        })
        .ok()
        .flatten()
    }

    pub fn set_clipboard(text: &str) -> bool {
        with_activity(|env, act| {
            let cls = app_class(env, act, EXTRAS)?;
            let t = env.new_string(text)?;
            env.call_static_method(
                &cls,
                "copy",
                "(Landroid/app/Activity;Ljava/lang/String;)Z",
                &[
                    jni::objects::JValue::Object(act),
                    jni::objects::JValue::Object(&t),
                ],
            )?
            .z()
        })
        .map_err(|e| log::warn!("copy: {e}"))
        .unwrap_or(false)
    }

    pub fn get_clipboard() -> Option<String> {
        with_activity(|env, act| {
            let cls = app_class(env, act, EXTRAS)?;
            let r = env
                .call_static_method(
                    &cls,
                    "paste",
                    "(Landroid/app/Activity;)Ljava/lang/String;",
                    &[jni::objects::JValue::Object(act)],
                )?
                .l()?;
            jstring_opt(env, r)
        })
        .ok()
        .flatten()
    }

    pub fn play_sound(sound: super::Sound) {
        let r = with_activity(|env, act| {
            let cls = app_class(env, act, EXTRAS)?;
            env.call_static_method(
                &cls,
                "sound",
                "(I)V",
                &[jni::objects::JValue::Int(sound as i32)],
            )?;
            Ok(())
        });
        if let Err(e) = r {
            log::warn!("sound: {e}");
        }
    }

    /// Wake the main loop from a background thread.
    pub fn update_wake() {
        if let Some(a) = app() {
            a.create_waker().wake();
        }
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
    /// No text dialogs on desktop.
    pub fn prompt_text(_title: &str, _initial: &str) -> bool {
        false
    }

    pub fn take_text() -> Option<String> {
        None
    }

    /// On desktop the "clipboard" is a file next to the saves.
    pub fn set_clipboard(text: &str) -> bool {
        super::write_atomic(&super::user_file("clipboard.json"), text.as_bytes()).is_ok()
    }

    pub fn get_clipboard() -> Option<String> {
        std::fs::read_to_string(super::user_file("clipboard.json")).ok()
    }

    pub fn play_sound(_sound: super::Sound) {}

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

/// Short sounds (Android only).
#[derive(Clone, Copy, Debug)]
pub enum Sound {
    Attack = 0,
    Alarm = 1,
    Victory = 2,
    Defeat = 3,
}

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
