use super::{Runtime, RuntimeError};

impl Runtime {

    pub fn set_cap_mode(&mut self, mode: crate::caps::CapMode) {
        self.caps = std::sync::Arc::new(crate::caps::CapDispatcher::new(mode));
    }

    pub(crate) fn current_caps_caller(&self) -> crate::caps::ModuleId {
        let url = self.current_module_url.last().cloned().unwrap_or_default();
        let provenance = if url.contains("/node_modules/") {
            crate::caps::ModuleProvenance::Dependency
        } else if url.starts_with("node:") {
            crate::caps::ModuleProvenance::Builtin
        } else {
            crate::caps::ModuleProvenance::Application
        };
        crate::caps::ModuleId { url, provenance }
    }

    pub fn require_timer_cap(&self, delay_ms: u64) -> Result<(), RuntimeError> {
        let caller = self.current_caps_caller();
        self.caps
            .require_scheduler(
                &crate::caps::Scheduler::none(),
                crate::caps::SchedulerOp::Timer(std::time::Duration::from_millis(delay_ms)),
                &caller,
            )
            .map_err(|e| RuntimeError::TypeError(e.to_string()))
    }

    pub fn require_microtask_cap(&self) -> Result<(), RuntimeError> {
        let caller = self.current_caps_caller();
        self.caps
            .require_scheduler(
                &crate::caps::Scheduler::none(),
                crate::caps::SchedulerOp::Microtask,
                &caller,
            )
            .map_err(|e| RuntimeError::TypeError(e.to_string()))
    }
}

pub(super) fn dynamic_method_getprop_diagnostic_flags() -> (bool, bool) {
    let read = || {
        (
            runtime_env_truthy("CRUFT_LEJIT_DYNAMIC_METHOD_GETPROP_CACHE_SPARSE_OUTCOME"),
            cruft_env_var("CRUFT_LEJIT_DYNAMIC_METHOD_GETPROP_CACHE_TRACE")
                .map(|value| value != "0" && !value.eq_ignore_ascii_case("false"))
                .unwrap_or(false),
        )
    };
    if cfg!(test) {
        return read();
    }
    thread_local! {
        static FLAGS: std::cell::OnceCell<(bool, bool)> = const { std::cell::OnceCell::new() };
    }
    FLAGS.with(|flags| *flags.get_or_init(read))
}

pub(super) fn cruft_env_var(name: &str) -> Result<String, std::env::VarError> {
    if cfg!(test) {
        return cruft_env_var_uncached(name);
    }
    thread_local! {
        static THREAD_CACHED: std::cell::RefCell<std::collections::HashMap<String, CachedEnvVar>> =
            std::cell::RefCell::new(std::collections::HashMap::new());
    }
    if let Some(value) = THREAD_CACHED.with(|cache| cache.borrow().get(name).cloned()) {
        return value.into_result();
    }
    static CACHED: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, CachedEnvVar>>,
    > = std::sync::OnceLock::new();
    let cache = CACHED.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(value) = guard.get(name) {
            THREAD_CACHED.with(|cache| {
                cache.borrow_mut().insert(name.to_string(), value.clone());
            });
            return value.clone().into_result();
        }
    }
    let value = CachedEnvVar::from_result(cruft_env_var_uncached(name));
    THREAD_CACHED.with(|cache| {
        cache.borrow_mut().insert(name.to_string(), value.clone());
    });
    if let Ok(mut guard) = cache.lock() {
        guard.insert(name.to_string(), value.clone());
    }
    value.into_result()
}

fn cruft_env_var_uncached(name: &str) -> Result<String, std::env::VarError> {
    std::env::var(name).or_else(|err| {
        if let Some(rest) = name.strip_prefix("CRUFT_") {
            std::env::var(format!("CRUFTLESS_{rest}"))
        } else {
            Err(err)
        }
    })
}

#[derive(Clone)]
enum CachedEnvVar {
    Value(String),
    NotPresent,
    NotUnicode(std::ffi::OsString),
}

impl CachedEnvVar {
    fn from_result(value: Result<String, std::env::VarError>) -> Self {
        match value {
            Ok(value) => Self::Value(value),
            Err(std::env::VarError::NotPresent) => Self::NotPresent,
            Err(std::env::VarError::NotUnicode(value)) => Self::NotUnicode(value),
        }
    }

    fn into_result(self) -> Result<String, std::env::VarError> {
        match self {
            Self::Value(value) => Ok(value),
            Self::NotPresent => Err(std::env::VarError::NotPresent),
            Self::NotUnicode(value) => Err(std::env::VarError::NotUnicode(value)),
        }
    }
}

pub(crate) fn cruft_env_var_os(name: &str) -> Option<std::ffi::OsString> {
    if cfg!(test) {
        return cruft_env_var_os_uncached(name);
    }
    thread_local! {
        static THREAD_CACHED: std::cell::RefCell<std::collections::HashMap<String, Option<std::ffi::OsString>>> =
            std::cell::RefCell::new(std::collections::HashMap::new());
    }
    if let Some(value) = THREAD_CACHED.with(|cache| cache.borrow().get(name).cloned()) {
        return value;
    }
    static CACHED: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, Option<std::ffi::OsString>>>,
    > = std::sync::OnceLock::new();
    let cache = CACHED.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(value) = guard.get(name) {
            THREAD_CACHED.with(|cache| {
                cache.borrow_mut().insert(name.to_string(), value.clone());
            });
            return value.clone();
        }
    }
    let value = cruft_env_var_os_uncached(name);
    THREAD_CACHED.with(|cache| {
        cache.borrow_mut().insert(name.to_string(), value.clone());
    });
    if let Ok(mut guard) = cache.lock() {
        guard.insert(name.to_string(), value.clone());
    }
    value
}

fn cruft_env_var_os_uncached(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name).or_else(|| {
        name.strip_prefix("CRUFT_")
            .and_then(|rest| std::env::var_os(format!("CRUFTLESS_{rest}")))
    })
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum DeviationUmbrella {
    Off,
    Node,
    Auto,
}

pub(super) fn runtime_env_truthy(name: &str) -> bool {
    if cfg!(test) {
        return runtime_env_truthy_uncached(name);
    }
    thread_local! {
        static THREAD_CACHED: std::cell::RefCell<std::collections::HashMap<String, bool>> =
            std::cell::RefCell::new(std::collections::HashMap::new());
    }
    if let Some(value) = THREAD_CACHED.with(|cache| cache.borrow().get(name).copied()) {
        return value;
    }
    static CACHED: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, bool>>> =
        std::sync::OnceLock::new();
    let cache = CACHED.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(value) = guard.get(name).copied() {
            THREAD_CACHED.with(|cache| {
                cache.borrow_mut().insert(name.to_string(), value);
            });
            return value;
        }
    }
    let value = runtime_env_truthy_uncached(name);
    THREAD_CACHED.with(|cache| {
        cache.borrow_mut().insert(name.to_string(), value);
    });
    if let Ok(mut guard) = cache.lock() {
        guard.insert(name.to_string(), value);
    }
    value
}

pub(super) fn runtime_env_truthy_or_default_unless_disabled(
    name: &str,
    disable_name: &str,
) -> bool {
    if cfg!(test) {
        return runtime_env_truthy_or_default_unless_disabled_uncached(name, disable_name);
    }
    thread_local! {
        static THREAD_CACHED: std::cell::RefCell<std::collections::HashMap<String, std::collections::HashMap<String, bool>>> =
            std::cell::RefCell::new(std::collections::HashMap::new());
    }

    if let Some(value) = THREAD_CACHED.with(|cache| {
        cache
            .borrow()
            .get(name)
            .and_then(|flags| flags.get(disable_name))
            .copied()
    }) {
        return value;
    }
    let key = (name.to_string(), disable_name.to_string());
    static CACHED: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<(String, String), bool>>,
    > = std::sync::OnceLock::new();
    let cache = CACHED.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(value) = guard.get(&key).copied() {
            THREAD_CACHED.with(|cache| {
                cache
                    .borrow_mut()
                    .entry(key.0.clone())
                    .or_default()
                    .insert(key.1.clone(), value);
            });
            return value;
        }
    }
    let value = runtime_env_truthy_or_default_unless_disabled_uncached(name, disable_name);
    THREAD_CACHED.with(|cache| {
        cache
            .borrow_mut()
            .entry(key.0.clone())
            .or_default()
            .insert(key.1.clone(), value);
    });
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, value);
    }
    value
}

fn runtime_env_truthy_uncached(name: &str) -> bool {
    cruft_env_var(name)
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

fn runtime_env_truthy_or_default_unless_disabled_uncached(name: &str, disable_name: &str) -> bool {
    if runtime_env_truthy_uncached(disable_name) {
        return false;
    }
    cruft_env_var(name)
        .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
        .unwrap_or(true)
}

fn deviations_umbrella_mode() -> DeviationUmbrella {
    match cruft_env_var("CRUFT_DEVIATIONS").ok() {
        Some(v)
            if v.eq_ignore_ascii_case("node")
                || v.eq_ignore_ascii_case("on")
                || v == "1"
                || v.eq_ignore_ascii_case("true") =>
        {
            DeviationUmbrella::Node
        }
        Some(v) if v.eq_ignore_ascii_case("auto") => DeviationUmbrella::Auto,
        Some(v)
            if v.eq_ignore_ascii_case("off")
                || v == "0"
                || v.eq_ignore_ascii_case("false")
                || v.is_empty() =>
        {
            DeviationUmbrella::Off
        }

        _ => DeviationUmbrella::Auto,
    }
}

static NODE_COMPAT_ENTRY_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

pub fn set_node_compat_entry_dir(dir: std::path::PathBuf) {
    let _ = NODE_COMPAT_ENTRY_DIR.set(dir);
}

fn node_modules_present_in_project() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        let start = NODE_COMPAT_ENTRY_DIR
            .get()
            .cloned()
            .or_else(|| std::env::current_dir().ok());
        let mut dir = match start {
            Some(d) => d,
            None => return false,
        };
        loop {
            if dir.join("node_modules").is_dir() {
                return true;
            }
            if !dir.pop() {
                return false;
            }
        }
    })
}

fn deviation_flag_enabled(explicit_var: &str) -> bool {
    if let Ok(v) = cruft_env_var(explicit_var) {
        return v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("on");
    }
    match deviations_umbrella_mode() {
        DeviationUmbrella::Node => true,
        DeviationUmbrella::Auto => node_modules_present_in_project(),
        DeviationUmbrella::Off => false,
    }
}

#[inline]

pub(super) fn legacy_caller_arguments_deviation_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    env_flag_memo(&CACHED, || {
        if let Ok(value) = cruft_env_var("CRUFT_DEVIATION_LEGACY_CALLER_ARGUMENTS") {
            return value == "1"
                || value.eq_ignore_ascii_case("true")
                || value.eq_ignore_ascii_case("on");
        }
        !matches!(deviations_umbrella_mode(), DeviationUmbrella::Off)
    })
}

pub(super) fn restricted_legacy_caller_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    env_flag_memo(&CACHED, || {
        cruft_env_var("CRUFT_LEGACY_CALLER_PROFILE").is_ok_and(|value| value == "restricted")
    })
}

pub(super) fn no_proper_tail_calls_deviation_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    env_flag_memo(&CACHED, || {
        deviation_flag_enabled("CRUFT_DEVIATION_NO_PROPER_TAIL_CALLS")
    })
}

pub(super) fn node_stack_size_call_depth_limit() -> Option<usize> {
    static CACHED: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        let kib = cruft_env_var("CRUFT_NODE_STACK_SIZE_KB")
            .ok()?
            .parse::<usize>()
            .ok()?;
        kib.checked_mul(25)?
            .checked_div(2)
            .filter(|limit| *limit > 0)
    })
}

pub(crate) fn date_local_timezone_deviation_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    env_flag_memo(&CACHED, || {
        deviation_flag_enabled("CRUFT_DEVIATION_DATE_LOCAL_TZ")
    })
}

pub(crate) fn node_error_stack_deviation_enabled() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    env_flag_memo(&CACHED, || {
        deviation_flag_enabled("CRUFT_DEVIATION_NODE_ERROR_STACK")
    })
}

pub(crate) fn env_flag_memo(
    cache: &'static std::sync::OnceLock<bool>,
    read: impl FnOnce() -> bool,
) -> bool {

    if cfg!(test) {
        return read();
    }
    *cache.get_or_init(read)
}
