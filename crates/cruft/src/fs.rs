
use crate::register::{
    arg_string, make_callable, make_callable_rooted, new_object, register_method,
    register_method_internal, register_method_on_rooted_host,
};
use std::time::Instant;

type FsWorkerJob = Box<dyn FnOnce() + Send + 'static>;
type FsWorkerQueue = std::sync::Arc<(
    std::sync::Mutex<std::collections::VecDeque<FsWorkerJob>>,
    std::sync::Condvar,
)>;

fn submit_fs_worker(job: FsWorkerJob) {
    static WORKERS: std::sync::OnceLock<FsWorkerQueue> = std::sync::OnceLock::new();
    let queue = WORKERS
        .get_or_init(|| {
            let queue: FsWorkerQueue = std::sync::Arc::new((
                std::sync::Mutex::new(std::collections::VecDeque::new()),
                std::sync::Condvar::new(),
            ));
            for _ in 0..4 {
                let worker_queue = std::sync::Arc::clone(&queue);
                std::thread::spawn(move || loop {
                    let job = {
                        let (lock, ready) = &*worker_queue;
                        let mut jobs = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                        while jobs.is_empty() {
                            jobs = ready
                                .wait(jobs)
                                .unwrap_or_else(|poisoned| poisoned.into_inner());
                        }
                        jobs.pop_front().expect("nonempty FS worker queue")
                    };
                    job();
                });
            }
            queue
        })
        .clone();
    let (lock, ready) = &*queue;
    lock.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push_back(job);
    ready.notify_one();
}

enum PathReadWorkerOutcome {
    Bytes(Vec<u8>),
    Open(std::io::Error),
    Read(std::io::Error),
}

fn read_path_on_worker(path: &str) -> PathReadWorkerOutcome {
    use std::io::Read as _;
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) => return PathReadWorkerOutcome::Open(error),
    };
    let mut bytes = Vec::new();
    match file.read_to_end(&mut bytes) {
        Ok(_) => PathReadWorkerOutcome::Bytes(bytes),
        Err(error) => PathReadWorkerOutcome::Read(error),
    }

}

#[cfg(unix)]
#[allow(unused_imports)]
use libc::{gid_t, mode_t, uid_t};
#[cfg(not(unix))]
#[allow(non_camel_case_types)]
type mode_t = u32;
#[cfg(not(unix))]
#[allow(non_camel_case_types)]
type uid_t = u32;
#[cfg(not(unix))]
#[allow(non_camel_case_types)]
type gid_t = u32;

fn arg_path_or_url(rt: &mut rusty_js_runtime::Runtime, args: &[Value], i: usize) -> String {
    if let Some(Value::Object(id)) = args.get(i) {
        if rt.obj(*id).is_buffer {
            if let Some(bytes) = rt.typed_array_view_bytes(*id) {
                return String::from_utf8_lossy(&bytes).into_owned();
            }
        }

        for slot in ["__url_href__", "href"] {
            if let Value::String(href) = rt.object_get(*id, slot) {
                if let Some(rest) = href.strip_prefix("file://") {

                    let rest = rest.split_once(['?', '#']).map(|(p, _)| p).unwrap_or(rest);
                    return percent_decode_path(rest);
                }
            }
        }
    }
    arg_string(args, i)
}

fn legacy_exists_path(rt: &mut Runtime, args: &[Value]) -> Option<String> {
    match args.first() {
        Some(Value::String(_)) => Some(arg_path_or_url(rt, args, 0)),
        Some(Value::Object(id)) if rt.obj(*id).is_buffer => Some(arg_path_or_url(rt, args, 0)),
        Some(Value::Object(id)) => {
            for slot in ["__url_href__", "href"] {
                if matches!(rt.object_get(*id, slot), Value::String(ref href) if href.as_str().starts_with("file:"))
                {
                    return Some(arg_path_or_url(rt, args, 0));
                }
            }
            None
        }
        _ => None,
    }
}

fn legacy_exists_arg_is_url(rt: &mut Runtime, args: &[Value]) -> bool {
    match args.first() {
        Some(Value::Object(id)) => matches!(rt.object_get(*id, "__url_href__"), Value::String(_)),
        _ => false,
    }
}

fn require_watch_path(rt: &mut Runtime, args: &[Value]) -> Result<(), RuntimeError> {
    if legacy_exists_path(rt, args).is_none() {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"filename\" argument must be of type string or an instance of Buffer or URL",
        ));
    }
    Ok(())
}

fn require_watch_path_and_listener(rt: &mut Runtime, args: &[Value]) -> Result<(), RuntimeError> {
    require_watch_path(rt, args)?;
    if !args.last().is_some_and(|listener| rt.is_callable(listener)) {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"listener\" argument must be of type function",
        ));
    }
    Ok(())
}

fn reject_nul_fs_path(rt: &mut Runtime, args: &[Value], index: usize) -> Result<(), RuntimeError> {
    if arg_path_or_url(rt, args, index).contains('\0') {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_VALUE",
            "The argument 'path' must be a string or Uint8Array without null bytes",
        ));
    }
    Ok(())
}

fn require_file_url_scheme(
    rt: &mut Runtime,
    args: &[Value],
    index: usize,
) -> Result<(), RuntimeError> {
    let Some(Value::Object(id)) = args.get(index) else {
        return Ok(());
    };
    let href =
        ["__url_href__", "href"]
            .into_iter()
            .find_map(|slot| match rt.object_get(*id, slot) {
                Value::String(value) => Some(value.as_str().to_string()),
                _ => None,
            });
    let Some(href) = href else {
        return Ok(());
    };
    if !href.starts_with("file:") {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_URL_SCHEME",
            "The URL must be of scheme file",
        ));
    }
    let authority_and_path = href.strip_prefix("file://").unwrap_or("");
    if !authority_and_path.starts_with('/') {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_FILE_URL_HOST",
            "File URL host must be empty",
        ));
    }
    let lower = authority_and_path.to_ascii_lowercase();
    if lower.contains("%2f") {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_FILE_URL_PATH",
            "File URL path must not include encoded / characters",
        ));
    }
    Ok(())
}

fn emit_unmanaged_fd_warning(rt: &mut Runtime, message: String) {
    let Value::Object(process) = rt.global_get("process") else {
        return;
    };
    let emit = rt.object_get(process, "emitWarning");
    if rt.is_callable(&emit) {
        let _ = rt.call_function(
            emit,
            Value::Object(process),
            vec![Value::String(Rc::new(
                rusty_js_runtime::value::JsString::from(message),
            ))],
        );
    }
}

fn required_chown_path(
    rt: &mut Runtime,
    args: &[Value],
    operation: &str,
) -> Result<String, RuntimeError> {
    let valid = match args.first() {
        Some(Value::String(_)) => true,
        Some(Value::Object(id)) => {
            rt.obj(*id).is_buffer
                || matches!(rt.object_get(*id, "__url_href__"), Value::String(_))
                || matches!(rt.object_get(*id, "href"), Value::String(_))
        }
        _ => false,
    };
    if valid {
        return Ok(arg_path_or_url(rt, args, 0));
    }
    let message = "The \"path\" argument must be of type string or an instance of Buffer or URL. Received undefined";
    if let Some(id) = rusty_js_runtime::intrinsics::make_error_instance(
        rt,
        "TypeError",
        &format!("ERR_INVALID_ARG_TYPE: {message}"),
    ) {
        rt.object_set(
            id,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "ERR_INVALID_ARG_TYPE",
            ))),
        );
        return Err(RuntimeError::Thrown(Value::Object(id)));
    }
    Err(RuntimeError::TypeError(format!(
        "{operation}: ERR_INVALID_ARG_TYPE: {message}"
    )))
}

fn required_statfs_path(rt: &mut Runtime, args: &[Value]) -> Result<String, RuntimeError> {
    let valid = match args.first() {
        Some(Value::String(_)) => true,
        Some(Value::Object(id)) => {
            rt.obj(*id).is_buffer
                || matches!(rt.object_get(*id, "__url_href__"), Value::String(_))
                || matches!(rt.object_get(*id, "href"), Value::String(_))
        }
        _ => false,
    };
    if valid {
        return Ok(arg_path_or_url(rt, args, 0));
    }
    Err(crate::node_stubs::node_code_error(
        rt,
        "TypeError",
        "ERR_INVALID_ARG_TYPE",
        "The \"path\" argument must be of type string or an instance of Buffer or URL. Received undefined",
    ))
}

fn required_link_path(
    rt: &mut Runtime,
    args: &[Value],
    index: usize,
    argument: &str,
) -> Result<String, RuntimeError> {
    let valid = match args.get(index) {
        Some(Value::String(_)) => true,
        Some(Value::Object(id)) => {
            rt.obj(*id).is_buffer
                || matches!(rt.object_get(*id, "__url_href__"), Value::String(_))
                || matches!(rt.object_get(*id, "href"), Value::String(_))
        }
        _ => false,
    };
    if valid {
        return Ok(arg_path_or_url(rt, args, index));
    }
    Err(crate::node_stubs::node_code_error(
        rt,
        "TypeError",
        "ERR_INVALID_ARG_TYPE",
        &format!(
            "The \"{argument}\" argument must be of type string or an instance of Buffer or URL"
        ),
    ))
}

fn required_symlink_args(
    rt: &mut Runtime,
    args: &[Value],
) -> Result<(String, String), RuntimeError> {
    let target = required_link_path(rt, args, 0, "target")?;
    let link = required_link_path(rt, args, 1, "path")?;
    match args.get(2).unwrap_or(&Value::Undefined) {
        Value::Undefined => {}
        Value::String(s) if matches!(s.as_str(), "file" | "dir" | "junction") => {}
        _ => {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_VALUE",
                "The \"type\" argument must be one of: 'dir', 'file', 'junction'",
            ));
        }
    }
    Ok((target, link))
}

fn required_copy_file_args(
    rt: &mut Runtime,
    args: &[Value],
) -> Result<(String, String, u32), RuntimeError> {
    let src = required_link_path(rt, args, 0, "src")?;
    let dst = required_link_path(rt, args, 1, "dest")?;
    let flags = match args.get(2).unwrap_or(&Value::Undefined) {
        Value::Undefined => 0,
        Value::Number(n) if n.is_finite() && n.fract() == 0.0 && *n >= 0.0 && *n <= 7.0 => {
            *n as u32
        }
        Value::Number(n) if !n.is_finite() || *n < 0.0 || n.fract() != 0.0 || *n > 7.0 => {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "RangeError",
                "ERR_OUT_OF_RANGE",
                "The value of \"mode\" is out of range",
            ));
        }
        _ => {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"mode\" argument must be of type number",
            ));
        }
    };
    Ok((src, dst, flags))
}

struct CpOptions {
    recursive: bool,
    filter: Option<Value>,
    force: bool,
    error_on_exist: bool,
    dereference: bool,
    verbatim_symlinks: bool,
    preserve_timestamps: bool,
}

fn required_cp_options(rt: &mut Runtime, args: &[Value]) -> Result<CpOptions, RuntimeError> {
    let Some(value) = args.get(2) else {
        return Ok(CpOptions {
            recursive: false,
            filter: None,
            force: true,
            error_on_exist: false,
            dereference: false,
            verbatim_symlinks: false,
            preserve_timestamps: false,
        });
    };
    let Value::Object(options) = value else {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"options\" argument must be of type object",
        ));
    };
    let bool_option =
        |rt: &mut Runtime, key: &str, default: bool| match read_stream_option(rt, *options, key)? {
            Value::Undefined => Ok(default),
            Value::Boolean(value) => Ok(value),
            _ => Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"options.{key}\" property must be of type boolean"),
            )),
        };
    let recursive = bool_option(rt, "recursive", false)?;
    let force = bool_option(rt, "force", true)?;
    let error_on_exist = bool_option(rt, "errorOnExist", false)?;

    let dereference = bool_option(rt, "dereference", false)?;
    let verbatim_symlinks = bool_option(rt, "verbatimSymlinks", false)?;
    let preserve_timestamps = bool_option(rt, "preserveTimestamps", false)?;
    match read_stream_option(rt, *options, "mode")? {
        Value::Undefined => {}
        Value::Number(mode)
            if mode.is_finite() && mode.fract() == 0.0 && (0.0..=7.0).contains(&mode) => {}
        Value::Number(_) => {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "RangeError",
                "ERR_OUT_OF_RANGE",
                "The value of \"mode\" is out of range",
            ));
        }
        _ => {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"options.mode\" property must be of type number",
            ));
        }
    }
    let filter = match read_stream_option(rt, *options, "filter")? {
        Value::Undefined => None,
        value if rt.is_callable(&value) => Some(value),
        _ => {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"options.filter\" property must be of type function",
            ));
        }
    };
    Ok(CpOptions {
        recursive,
        filter,
        force,
        error_on_exist,
        dereference,
        verbatim_symlinks,
        preserve_timestamps,
    })
}

fn reject_cp_destination_inside_source(
    rt: &mut Runtime,
    src: &str,
    dst: &str,
) -> Result<(), RuntimeError> {
    let Ok(source) = std::fs::canonicalize(src) else {

        return Ok(());
    };
    let Ok(destination) = std::fs::canonicalize(dst) else {

        return Ok(());
    };
    if destination.starts_with(&source) {
        return Err(RuntimeError::Thrown(fs_error_object_full(
            rt,
            "ERR_FS_CP_EINVAL",
            "Invalid src or dest: destination is inside source",
            Some("cp"),
            Some(src),
        )));
    }
    Ok(())
}

fn reject_cp_cross_tree_symlinks(
    rt: &mut Runtime,
    src: &str,
    dst: &str,
) -> Result<(), RuntimeError> {
    let Ok(source_root) = std::fs::canonicalize(src) else {
        return Ok(());
    };
    let Ok(destination_root) = std::fs::canonicalize(dst) else {
        return Ok(());
    };

    fn resolved_link(path: &std::path::Path) -> Option<std::path::PathBuf> {
        let target = std::fs::read_link(path).ok()?;
        let target = if target.is_absolute() {
            target
        } else {
            path.parent()?.join(target)
        };
        std::fs::canonicalize(target).ok()
    }

    fn inspect(
        rt: &mut Runtime,
        source_root: &std::path::Path,
        destination_root: &std::path::Path,
        source: &std::path::Path,
        destination: &std::path::Path,
    ) -> Result<(), RuntimeError> {
        let source_metadata = std::fs::symlink_metadata(source)
            .map_err(|e| fs_throw(rt, "cp", &source.to_string_lossy(), e))?;
        if source_metadata.file_type().is_symlink()
            && std::fs::symlink_metadata(destination).is_ok()
            && resolved_link(source).as_ref().is_some_and(|target| {
                target.starts_with(destination_root)
                    && std::fs::metadata(target)
                        .map(|metadata| metadata.is_dir())
                        .unwrap_or(false)
            })
        {
            return Err(RuntimeError::Thrown(fs_error_object_full(
                rt,
                "ERR_FS_CP_EINVAL",
                "Invalid src or dest: source contains a symlink to destination",
                Some("cp"),
                Some(&source.to_string_lossy()),
            )));
        }
        if std::fs::symlink_metadata(destination)
            .map(|metadata| metadata.file_type().is_symlink())
            .unwrap_or(false)
            && resolved_link(destination).as_ref().is_some_and(|target| {
                target.starts_with(source_root)
                    && std::fs::metadata(target)
                        .map(|metadata| metadata.is_dir())
                        .unwrap_or(false)
            })
        {
            return Err(RuntimeError::Thrown(fs_error_object_full(
                rt,
                "ERR_FS_CP_SYMLINK_TO_SUBDIRECTORY",
                "Invalid src or dest: destination contains a symlink to a subdirectory of source",
                Some("cp"),
                Some(&destination.to_string_lossy()),
            )));
        }
        if source_metadata.is_dir() {
            for entry in std::fs::read_dir(source)
                .map_err(|e| fs_throw(rt, "cp", &source.to_string_lossy(), e))?
            {
                let entry = entry.map_err(|e| fs_throw(rt, "cp", &source.to_string_lossy(), e))?;
                inspect(
                    rt,
                    source_root,
                    destination_root,
                    &entry.path(),
                    &destination.join(entry.file_name()),
                )?;
            }
        }
        Ok(())
    }

    inspect(
        rt,
        &source_root,
        &destination_root,
        &source_root,
        &destination_root,
    )
}

fn required_mkdir_recursive(rt: &mut Runtime, args: &[Value]) -> Result<bool, RuntimeError> {
    let Some(Value::Object(options)) = args.get(1) else {
        return Ok(false);
    };
    let value = read_stream_option(rt, *options, "recursive")?;
    match value {
        Value::Undefined => Ok(false),
        Value::Boolean(value) => Ok(value),
        value => {
            let suffix =
                rusty_js_runtime::node_received::received_suffix(rt, Some(&(&value).clone()));
            Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"options.recursive\" property must be of type boolean.{suffix}"),
            ))
        }
    }
}

fn required_mkdtemp_prefix(rt: &mut Runtime, args: &[Value]) -> Result<String, RuntimeError> {
    let prefix = required_mkdtemp_prefix_inner(rt, args)?;
    if prefix.ends_with('X') {
        emit_process_warning_once(
            rt,
            "__cruft_mkdtemp_nonportable_warned",
            "mkdtemp() templates ending with X are not portable. For details see: https://nodejs.org/api/fs.html",
        );
    }
    Ok(prefix)
}

fn emit_process_warning_once(rt: &mut Runtime, marker: &str, message: &str) {
    let Value::Object(process) = crate::process::canonical_process(rt) else {
        return;
    };
    if matches!(rt.object_get(process, marker), Value::Boolean(true)) {
        return;
    }
    rt.object_set(process, marker.into(), Value::Boolean(true));
    let emit_warning = rt.object_get(process, "emitWarning");
    if rt.is_callable(&emit_warning) {
        let _ = rt.call_function(
            emit_warning,
            Value::Object(process),
            vec![Value::String(Rc::new(
                rusty_js_runtime::value::JsString::from(message),
            ))],
        );
    }
}

fn required_mkdtemp_prefix_inner(rt: &mut Runtime, args: &[Value]) -> Result<String, RuntimeError> {
    match args.first() {
        Some(Value::String(prefix)) => Ok(prefix.as_str().to_string()),
        Some(Value::Object(id))
            if rt.obj(*id).is_buffer
                || matches!(rt.object_get(*id, "__url_href__"), Value::String(_))
                || matches!(rt.object_get(*id, "href"), Value::String(_)) =>
        {
            Ok(arg_path_or_url(rt, args, 0))
        }
        Some(Value::Object(id)) if rt.typed_array_view_bytes(*id).is_some() => {
            Ok(String::from_utf8_lossy(&rt.typed_array_view_bytes(*id).unwrap()).into_owned())
        }
        _ => Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"prefix\" argument must be of type string or an instance of Buffer or URL",
        )),
    }
}

fn required_chown_id(
    rt: &mut Runtime,
    value: Option<&Value>,
    argument: &str,
) -> Result<uid_t, RuntimeError> {
    if let Some(Value::Number(id)) = value {
        if !id.is_finite() || id.fract() != 0.0 {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "RangeError",
                "ERR_OUT_OF_RANGE",
                &format!(
                    "The value of \"{argument}\" is out of range. It must be an integer. Received {}",
                    read_number_display(*id)
                ),
            ));
        }
        if *id < -1.0 || *id > u32::MAX as f64 {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "RangeError",
                "ERR_OUT_OF_RANGE",
                &format!(
                    "The value of \"{argument}\" is out of range. It must be >= -1 && <= {}. Received {}",
                    u32::MAX,
                    read_number_display(*id)
                ),
            ));
        }
        return Ok(*id as uid_t);
    }
    let message = format!("The \"{argument}\" argument must be of type number");
    let error = rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", &message)
        .map(|id| {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_INVALID_ARG_TYPE",
                ))),
            );
            Value::Object(id)
        })
        .unwrap_or_else(|| {
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message)))
        });
    Err(RuntimeError::Thrown(error))
}

fn chown_ids_are_no_change(args: &[Value]) -> bool {
    matches!(args.get(1), Some(Value::Number(uid)) if *uid == -1.0)
        && matches!(args.get(2), Some(Value::Number(gid)) if *gid == -1.0)
}

fn percent_decode_path(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = [bytes[i + 1], bytes[i + 2]];
            if hex.iter().all(u8::is_ascii_hexdigit) {
                let hv = |c: u8| (c as char).to_digit(16).unwrap() as u8;
                out.push(hv(hex[0]) * 16 + hv(hex[1]));
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn validate_file_url_path_utf8(
    rt: &mut Runtime,
    args: &[Value],
    index: usize,
) -> Result<(), RuntimeError> {
    let Some(Value::Object(id)) = args.get(index) else {
        return Ok(());
    };
    let href =
        ["__url_href__", "href"]
            .into_iter()
            .find_map(|slot| match rt.object_get(*id, slot) {
                Value::String(href) if href.as_str().starts_with("file://") => {
                    Some(href.as_str().to_string())
                }
                _ => None,
            });
    let Some(href) = href else {
        return Ok(());
    };
    let path = href[7..]
        .split_once(['?', '#'])
        .map(|(path, _)| path)
        .unwrap_or(&href[7..]);
    let bytes = path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes[cursor] == b'%' {
            if cursor + 2 >= bytes.len()
                || !bytes[cursor + 1].is_ascii_hexdigit()
                || !bytes[cursor + 2].is_ascii_hexdigit()
            {
                return Err(invalid_file_url_uri_error(rt));
            }
            let hex = |byte: u8| (byte as char).to_digit(16).unwrap() as u8;
            decoded.push(hex(bytes[cursor + 1]) * 16 + hex(bytes[cursor + 2]));
            cursor += 3;
        } else {
            decoded.push(bytes[cursor]);
            cursor += 1;
        }
    }
    if String::from_utf8(decoded).is_err() {
        return Err(invalid_file_url_uri_error(rt));
    }
    Ok(())
}

fn invalid_file_url_uri_error(rt: &mut Runtime) -> RuntimeError {
    match rusty_js_runtime::intrinsics::make_error_instance(rt, "URIError", "URI malformed") {
        Some(error) => RuntimeError::Thrown(Value::Object(error)),
        None => RuntimeError::TypeError("URI malformed".into()),
    }
}
use rusty_js_runtime::caps;
use rusty_js_runtime::caps::{ModuleId, ModuleProvenance};
use rusty_js_runtime::promise::{new_promise, reject_promise, resolve_promise};
use rusty_js_runtime::value::{Object, ObjectRef, PropertyDescriptor, PropertyKey};
use rusty_js_runtime::{AgentId, HostEnqueuePhase, HostHook, Runtime, RuntimeError, Value};
#[cfg(unix)]
use std::ffi::CString;

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd"
))]
unsafe extern "C" {
    fn lchmod(path: *const libc::c_char, mode: mode_t) -> libc::c_int;
}

#[cfg(unix)]
fn seconds_to_timespec(seconds: f64) -> libc::timespec {
    let clamped = seconds.max(0.0);
    let secs = clamped.trunc();
    let nanos = ((clamped - secs) * 1_000_000_000.0).round();
    libc::timespec {
        tv_sec: secs as libc::time_t,
        tv_nsec: nanos.min(999_999_999.0) as libc::c_long,
    }
}

pub(crate) fn check_fs(rt: &mut Runtime, op: caps::FsOp) -> Result<(), RuntimeError> {

    if crate::permission::enabled()
        && !matches!(
            rt.caps.mode,
            caps::CapMode::Sealed | caps::CapMode::SealedDeps
        )
    {
        let (read, path) = match &op {
            caps::FsOp::Read(path) | caps::FsOp::List(path) | caps::FsOp::Stat(path) => {
                (true, path)
            }
            caps::FsOp::Write(path) | caps::FsOp::Mkdir(path) | caps::FsOp::Remove(path) => {
                (false, path)
            }
        };
        let target = std::fs::canonicalize(path).unwrap_or_else(|_| {
            if path.is_absolute() {
                path.clone()
            } else {
                std::env::current_dir()
                    .map(|cwd| cwd.join(path))
                    .unwrap_or_else(|_| path.clone())
            }
        });
        let granted = crate::permission::allows_fs(read, &target);
        if !granted {
            let permission = if read {
                "FileSystemRead"
            } else {
                "FileSystemWrite"
            };
            let message = format!(
                "Access to this API has been restricted. Use --allow-fs-{} to manage permissions.",
                if read { "read" } else { "write" },
            );
            if let Some(error) =
                rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &message)
            {
                rt.object_set(
                    error,
                    "code".into(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        "ERR_ACCESS_DENIED",
                    ))),
                );
                rt.object_set(
                    error,
                    "permission".into(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(permission))),
                );
                rt.object_set(
                    error,
                    "resource".into(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        path.display().to_string(),
                    ))),
                );
                return Err(RuntimeError::Thrown(Value::Object(error)));
            }
            return Err(RuntimeError::TypeError(message));
        }
    }
    let url = rt.current_module_url.last().cloned().unwrap_or_default();
    let provenance = if url.contains("/node_modules/") {
        ModuleProvenance::Dependency
    } else if url.starts_with("node:") {
        ModuleProvenance::Builtin
    } else {
        ModuleProvenance::Application
    };
    let caller = ModuleId { url, provenance };
    rt.caps
        .require_fs(&caps::Fs::none(), op, &caller)
        .map_err(|e| RuntimeError::TypeError(e.to_string()))
}

fn check_symlink_permissions(rt: &mut Runtime) -> Result<(), RuntimeError> {
    if crate::permission::enabled()
        && !(crate::permission::has("fs.read", None) && crate::permission::has("fs.write", None))
    {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "Error",
            "ERR_ACCESS_DENIED",
            "symlink API requires full fs.read and fs.write permissions",
        ));
    }
    Ok(())
}
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

fn fs_completion_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        std::env::var("CRUFT_FS_COMPLETION_TRACE")
            .or_else(|_| std::env::var("CRUFT_PROFILE_FS_COMPLETION"))
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn fs_trace_path(path: &str) -> String {
    const MAX: usize = 180;
    if path.len() <= MAX {
        path.to_string()
    } else {
        format!("...{}", &path[path.len() - MAX..])
    }
}

fn trace_fs_completion(phase: &str, id: u64, path: &str, detail: impl AsRef<str>) {
    if !fs_completion_trace_enabled() {
        return;
    }
    eprintln!(
        "[fs-completion-trace] op=readFile phase={phase} id={id} path={} {}",
        fs_trace_path(path),
        detail.as_ref()
    );
}

fn poll_io_trace_enabled() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        std::env::var("CRUFT_POLL_IO_TRACE")
            .or_else(|_| std::env::var("CRUFT_PROFILE_POLL_IO"))
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn trace_poll_io(stage: &str, detail: impl AsRef<str>) {
    if !poll_io_trace_enabled() {
        return;
    }
    eprintln!(
        "[poll-io-trace pid={}] stage={stage} {}",
        std::process::id(),
        detail.as_ref()
    );
}

enum FsOp {
    Read {
        path: String,
        encoding: Option<String>,
        options: Option<Value>,
    },
    ReadFd {
        fd: i32,
        encoding: Option<String>,
        options: Option<Value>,
    },
    Write {
        path: String,
        data: Vec<u8>,
        flag: String,
        mode: Option<u32>,
    },
    ReadDir {
        path: String,
        with_file_types: bool,
        recursive: bool,
    },
    Exists {
        path: String,
    },
}

struct PendingFsOp {
    id: u64,
    promise: ObjectRef,
    op: FsOp,
    callback: Option<Value>,
}

thread_local! {
    static PENDING: RefCell<Vec<PendingFsOp>> = RefCell::new(Vec::new());
    static NEXT_PENDING_ID: RefCell<u64> = RefCell::new(1);

    static WATCHERS: RefCell<Vec<WatchEntry>> = RefCell::new(Vec::new());
    static NEXT_WATCH_ID: RefCell<u64> = RefCell::new(1);
    static NEXT_WATCH_EVENT_ID: RefCell<u64> = RefCell::new(1);

    static ACTIVE_CALLBACK_REQUESTS: RefCell<Vec<(AgentId, ObjectRef)>> = const { RefCell::new(Vec::new()) };
}

struct WatchEntry {
    agent_id: AgentId,
    id: u64,
    path: String,
    listeners: Vec<Value>,
    ignore: Option<Value>,
    filename_encoding: Option<String>,
    recursive: bool,

    snapshot: BTreeMap<String, (Option<f64>, Option<u64>, bool)>,

    last_mtime: Option<f64>,

    last_size: Option<u64>,

    watcher_obj: ObjectRef,

    interval_ms: u64,
    last_polled: std::time::Instant,

    stat_watcher: bool,

    stat_bigint: bool,
    stat_initial_pending: bool,
    native_events: Option<Receiver<NativeWatchEvent>>,
    native_alive: Option<Arc<AtomicBool>>,

    refed: bool,
}

struct NativeWatchEvent {
    event: String,
    filename: String,
}

fn notify_watch_wake(wake: &Arc<(Mutex<u64>, Condvar)>) {
    let (lock, cv) = &**wake;
    let mut generation = lock.lock().unwrap();
    *generation = generation.wrapping_add(1);
    cv.notify_all();
}

#[cfg(target_os = "linux")]
fn start_native_directory_watch(
    path: &str,
    wake: Arc<(Mutex<u64>, Condvar)>,
) -> Option<(Receiver<NativeWatchEvent>, Arc<AtomicBool>)> {

    let watched_basename = std::path::Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let path = CString::new(path).ok()?;
    let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    if fd < 0 {
        return None;
    }
    let mask = libc::IN_CREATE
        | libc::IN_DELETE
        | libc::IN_MOVED_FROM
        | libc::IN_MOVED_TO
        | libc::IN_MODIFY
        | libc::IN_CLOSE_WRITE;
    if unsafe { libc::inotify_add_watch(fd, path.as_ptr(), mask) } < 0 {
        unsafe { libc::close(fd) };
        return None;
    }
    let (sender, receiver) = mpsc::channel();
    let alive = Arc::new(AtomicBool::new(true));
    let thread_alive = alive.clone();
    std::thread::spawn(move || {
        let mut bytes = [0u8; 4096];
        while thread_alive.load(Ordering::Acquire) {
            let count = unsafe { libc::read(fd, bytes.as_mut_ptr().cast(), bytes.len()) };
            if count <= 0 {
                std::thread::sleep(std::time::Duration::from_millis(2));
                continue;
            }
            let mut offset = 0usize;
            while offset + std::mem::size_of::<libc::inotify_event>() <= count as usize {
                let event = unsafe { &*(bytes[offset..].as_ptr().cast::<libc::inotify_event>()) };
                let name_start = offset + std::mem::size_of::<libc::inotify_event>();
                let name_end = (name_start + event.len as usize).min(count as usize);
                let name = String::from_utf8_lossy(&bytes[name_start..name_end])
                    .trim_end_matches('\0')
                    .to_string();
                let kind = if event.mask & (libc::IN_MODIFY | libc::IN_CLOSE_WRITE) != 0 {
                    "change"
                } else {
                    "rename"
                };
                let filename = if name.is_empty() {
                    watched_basename.clone()
                } else {
                    name
                };
                if !filename.is_empty()
                    && sender
                        .send(NativeWatchEvent {
                            event: kind.to_string(),
                            filename,
                        })
                        .is_ok()
                {
                    notify_watch_wake(&wake);
                }
                offset = name_start + event.len as usize;
            }
        }
        unsafe { libc::close(fd) };
    });
    Some((receiver, alive))
}

#[cfg(not(target_os = "linux"))]
fn start_native_directory_watch(
    _path: &str,
    _wake: Arc<(Mutex<u64>, Condvar)>,
) -> Option<(Receiver<NativeWatchEvent>, Arc<AtomicBool>)> {
    None
}

fn watch_root_key(id: u64) -> String {
    format!("fs:watch:{id}")
}

fn watch_event_root_key(id: u64) -> String {
    format!("fs:watch:event:{id}")
}

fn register_watcher(
    rt: &mut Runtime,
    path: String,
    listeners: Vec<Value>,
    ignore: Option<Value>,
    filename_encoding: Option<String>,
    recursive: bool,
    watcher_obj: ObjectRef,
    interval_ms: u64,
    stat_watcher: bool,
    stat_bigint: bool,
) -> u64 {
    let id = NEXT_WATCH_ID.with(|c| {
        let mut c = c.borrow_mut();
        let id = *c;
        *c += 1;
        id
    });
    let (last_mtime, last_size) = mtime_size(&path);
    let snapshot = watch_snapshot(&path, recursive);

    let (native_events, native_alive) = (!stat_watcher && !recursive)
        .then(|| start_native_directory_watch(&path, rt.agent_wake_handle()))
        .flatten()
        .map(|(receiver, alive)| (Some(receiver), Some(alive)))
        .unwrap_or((None, None));
    let mut roots = vec![Value::Object(watcher_obj)];
    for slot in [FS_LISTENERS_SLOT, "__cruft_fs_once_listeners"] {
        if let Value::Object(registry) = rt.object_get(watcher_obj, slot) {
            roots.push(Value::Object(registry));
        }
    }
    roots.extend(listeners.iter().cloned());
    if let Some(ignore) = ignore.clone() {
        roots.push(ignore);
    }
    rt.retain_host_roots(watch_root_key(id), roots);
    WATCHERS.with(|w| {
        w.borrow_mut().push(WatchEntry {
            agent_id: rt.agent_id(),
            id,
            path,
            listeners,
            ignore,
            filename_encoding,
            recursive,
            snapshot,
            last_mtime,
            last_size,
            watcher_obj,
            interval_ms,
            last_polled: std::time::Instant::now(),
            stat_watcher,
            stat_bigint,
            stat_initial_pending: stat_watcher,
            native_events,
            native_alive,
            refed: true,
        });
    });
    id
}

fn refresh_watcher_roots(rt: &mut Runtime, entry: &WatchEntry) {
    let mut roots = vec![Value::Object(entry.watcher_obj)];
    for slot in [FS_LISTENERS_SLOT, "__cruft_fs_once_listeners"] {
        if let Value::Object(registry) = rt.object_get(entry.watcher_obj, slot) {
            roots.push(Value::Object(registry));
        }
    }
    roots.extend(entry.listeners.iter().cloned());
    if let Some(ignore) = entry.ignore.clone() {
        roots.push(ignore);
    }
    rt.retain_host_roots(watch_root_key(entry.id), roots);
}

fn refresh_watcher_listener_roots(rt: &mut Runtime, id: u64, listener: Value) {
    if !rt.is_callable(&listener) {
        return;
    }
    let agent_id = rt.agent_id();
    let updated = WATCHERS.with(|w| {
        let mut w = w.borrow_mut();
        let Some(entry) = w
            .iter_mut()
            .find(|entry| entry.agent_id == agent_id && entry.id == id)
        else {
            return None;
        };
        Some((
            entry.watcher_obj,
            entry.listeners.clone(),
            entry.ignore.clone(),
            entry.filename_encoding.clone(),
        ))
    });
    if let Some((watcher_obj, listeners, ignore, filename_encoding)) = updated {
        let entry = WatchEntry {
            agent_id,
            id,
            path: String::new(),
            listeners,
            ignore,
            filename_encoding,
            recursive: false,
            snapshot: BTreeMap::new(),
            last_mtime: None,
            last_size: None,
            watcher_obj,
            interval_ms: 0,
            last_polled: std::time::Instant::now(),
            stat_watcher: false,
            stat_bigint: false,
            stat_initial_pending: false,
            native_events: None,
            native_alive: None,
            refed: false,
        };
        refresh_watcher_roots(rt, &entry);
    }
}

fn set_watcher_ref(rt: &Runtime, id: u64, refed: bool) {
    let agent_id = rt.agent_id();
    WATCHERS.with(|w| {
        if let Some(entry) = w
            .borrow_mut()
            .iter_mut()
            .find(|entry| entry.agent_id == agent_id && entry.id == id)
        {
            entry.refed = refed;
        }
    });
}

fn unregister_watcher(rt: &mut Runtime, id: u64) {
    let agent_id = rt.agent_id();
    let removed = WATCHERS.with(|w| {
        let mut w = w.borrow_mut();
        let before = w.len();
        w.retain(|e| {
            let keep = e.id != id || e.agent_id != agent_id;
            if !keep {
                if let Some(alive) = &e.native_alive {
                    alive.store(false, Ordering::Release);
                }
            }
            keep
        });
        w.len() != before
    });
    if removed {
        rt.release_host_roots(&watch_root_key(id));
    }
}

fn close_watcher(rt: &mut Runtime, watcher: ObjectRef, id: u64) {
    if matches!(
        rt.object_get(watcher, "__cruft_watcher_closed"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(watcher, "__cruft_watcher_closed", Value::Boolean(true));
    unregister_watcher(rt, id);

    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "fs.watch close",
        vec![watcher],
        move |rt| {
            fs_emit(rt, watcher, "close", Vec::new());
            Ok(())
        },
    );
}

fn unregister_watchers_by_path(rt: &mut Runtime, path: &str) {
    let agent_id = rt.agent_id();
    let removed: Vec<u64> = WATCHERS.with(|w| {
        let mut w = w.borrow_mut();
        let mut removed = Vec::new();
        w.retain(|e| {
            let keep = e.path != path || e.agent_id != agent_id;
            if !keep {
                if let Some(alive) = &e.native_alive {
                    alive.store(false, Ordering::Release);
                }
                removed.push(e.id);
            }
            keep
        });
        removed
    });
    for id in removed {
        rt.release_host_roots(&watch_root_key(id));
    }
}

fn remove_watchfile_listener(rt: &mut Runtime, path: &str, listener: &Value) {
    let agent_id = rt.agent_id();
    let disposition = WATCHERS.with(|watchers| {
        let mut watchers = watchers.borrow_mut();
        let Some(index) = watchers.iter().position(|entry| {
            entry.agent_id == agent_id && entry.stat_watcher && entry.path == path
        }) else {
            return None;
        };
        let entry = &mut watchers[index];
        if let Some(index) = entry
            .listeners
            .iter()
            .position(|candidate| candidate == listener)
        {
            entry.listeners.remove(index);
        }
        Some((entry.id, entry.listeners.is_empty()))
    });
    let Some((id, empty)) = disposition else {
        return;
    };
    if empty {
        unregister_watcher(rt, id);
    } else {
        let snapshot = WATCHERS.with(|watchers| {
            watchers
                .borrow()
                .iter()
                .find(|entry| entry.agent_id == agent_id && entry.id == id)
                .map(|entry| {
                    (
                        entry.watcher_obj,
                        entry.listeners.clone(),
                        entry.ignore.clone(),
                        entry.filename_encoding.clone(),
                    )
                })
        });
        if let Some((watcher_obj, listeners, ignore, filename_encoding)) = snapshot {
            let entry = WatchEntry {
                agent_id,
                id,
                path: String::new(),
                listeners,
                ignore,
                filename_encoding,
                recursive: false,
                snapshot: BTreeMap::new(),
                last_mtime: None,
                last_size: None,
                watcher_obj,
                interval_ms: 0,
                last_polled: std::time::Instant::now(),
                stat_watcher: true,
                stat_bigint: false,
                stat_initial_pending: false,
                native_events: None,
                native_alive: None,
                refed: false,
            };
            refresh_watcher_roots(rt, &entry);
        }
    }
}

fn mtime_size(path: &str) -> (Option<f64>, Option<u64>) {
    match std::fs::metadata(path) {
        Ok(md) => {
            let mt = md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs_f64());
            (mt, Some(md.len()))
        }
        Err(_) => (None, None),
    }
}

fn watch_snapshot(
    path: &str,
    recursive: bool,
) -> BTreeMap<String, (Option<f64>, Option<u64>, bool)> {
    fn fingerprint(metadata: &std::fs::Metadata) -> (Option<f64>, Option<u64>, bool) {
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs_f64());
        (modified, Some(metadata.len()), metadata.is_dir())
    }

    fn visit(
        root: &Path,
        directory: &Path,
        recursive: bool,
        out: &mut BTreeMap<String, (Option<f64>, Option<u64>, bool)>,
    ) {
        let Ok(entries) = std::fs::read_dir(directory) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            let Ok(relative) = path.strip_prefix(root) else {
                continue;
            };
            let relative = relative.to_string_lossy().replace('\\', "/");
            let is_dir = metadata.is_dir();
            out.insert(relative, fingerprint(&metadata));
            if recursive && is_dir {
                visit(root, &path, recursive, out);
            }
        }
    }

    let mut snapshot = BTreeMap::new();
    let root = PathBuf::from(path);
    if root.is_dir() {
        visit(&root, &root, recursive, &mut snapshot);
    } else if let Ok(metadata) = std::fs::metadata(&root) {
        if let Some(filename) = root.file_name() {
            snapshot.insert(
                filename.to_string_lossy().into_owned(),
                fingerprint(&metadata),
            );
        }
    }
    snapshot
}

fn watch_glob_matches(pattern: &str, value: &str) -> bool {
    let pattern = pattern.as_bytes();
    let value = value.as_bytes();
    let (mut p, mut v, mut star, mut resume) = (0usize, 0usize, None, 0usize);
    while v < value.len() {
        if p < pattern.len() && pattern[p] == value[v] {
            p += 1;
            v += 1;
        } else if p < pattern.len() && pattern[p] == b'*' {
            star = Some(p);
            p += 1;
            resume = v;
        } else if let Some(star_index) = star {
            p = star_index + 1;
            resume += 1;
            v = resume;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == b'*' {
        p += 1;
    }
    p == pattern.len()
}

fn watch_is_ignored(rt: &mut Runtime, ignore: &Value, filename: &str) -> bool {
    match ignore {
        Value::String(pattern) => watch_glob_matches(pattern.as_str(), filename),
        Value::Object(object) if rt.is_callable(ignore) => rt
            .call_function(
                ignore.clone(),
                Value::Undefined,
                vec![Value::String(Rc::new(
                    rusty_js_runtime::value::JsString::from(filename),
                ))],
            )
            .map(|value| rusty_js_runtime::abstract_ops::to_boolean(&value))
            .unwrap_or(false),
        Value::Object(object) => {
            if matches!(
                rt.obj(*object).internal_kind,
                rusty_js_runtime::value::InternalKind::RegExp(_)
            ) {
                let test = rt.object_get(*object, "test");
                return rt
                    .call_function(
                        test,
                        Value::Object(*object),
                        vec![Value::String(Rc::new(
                            rusty_js_runtime::value::JsString::from(filename),
                        ))],
                    )
                    .map(|value| rusty_js_runtime::abstract_ops::to_boolean(&value))
                    .unwrap_or(false);
            }
            (0..rt.array_length(*object)).any(|index| {
                watch_is_ignored(rt, &rt.object_get(*object, &index.to_string()), filename)
            })
        }
        _ => false,
    }
}

fn validate_watch_ignore(rt: &mut Runtime, value: &Value) -> Result<(), RuntimeError> {
    match value {
        Value::String(pattern) if pattern.is_empty() => Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_VALUE",
            "The \"options.ignore\" property must not be an empty string",
        )),
        Value::String(_) => Ok(()),
        Value::Object(object) if rt.is_callable(value) => Ok(()),
        Value::Object(object)
            if matches!(
                rt.obj(*object).internal_kind,
                rusty_js_runtime::value::InternalKind::RegExp(_)
            ) =>
        {
            Ok(())
        }
        Value::Object(object)
            if matches!(
                rt.obj(*object).internal_kind,
                rusty_js_runtime::value::InternalKind::Array
            ) =>
        {
            for index in 0..rt.array_length(*object) {
                validate_watch_ignore(rt, &rt.object_get(*object, &index.to_string()))?;
            }
            Ok(())
        }
        _ => Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"options.ignore\" property must be a string, RegExp, function, or array",
        )),
    }
}

fn pending_root_key(id: u64) -> String {
    format!("fs:pending:{id}")
}

fn push_pending(rt: &mut Runtime, promise: ObjectRef, op: FsOp, callback: Option<Value>) {
    let id = NEXT_PENDING_ID.with(|c| {
        let mut c = c.borrow_mut();
        let id = *c;
        *c += 1;
        id
    });
    let mut roots = vec![Value::Object(promise)];
    if let Some(cb) = callback.clone() {
        roots.push(cb);
    }
    match &op {
        FsOp::Read {
            options: Some(options),
            ..
        }
        | FsOp::ReadFd {
            options: Some(options),
            ..
        } => roots.push(options.clone()),
        _ => {}
    }
    rt.retain_host_roots(pending_root_key(id), roots);
    PENDING.with(|q| {
        q.borrow_mut().push(PendingFsOp {
            id,
            promise,
            op,
            callback,
        })
    });
}

fn drain_pending() -> Vec<PendingFsOp> {
    PENDING.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

fn trailing_callback(rt: &Runtime, args: &[Value]) -> Option<Value> {
    args.last().cloned().filter(|v| rt.is_callable(v))
}

fn fh_current_fd(rt: &mut Runtime) -> Result<Value, RuntimeError> {
    let Value::Object(this) = rt.current_this() else {
        return Ok(Value::Undefined);
    };
    rt.read_property(this, "fd")
}

fn fh_was_transferred(rt: &mut Runtime) -> bool {
    matches!(
        rt.current_this(),
        Value::Object(this)
            if matches!(rt.object_get(this, "__cruft_filehandle_transferred"), Value::Boolean(true))
    )
}

fn fh_is_closed(rt: &mut Runtime) -> bool {
    matches!(
        rt.current_this(),
        Value::Object(this)
            if matches!(rt.object_get(this, "__cruft_filehandle_closed"), Value::Boolean(true))
    )
}

fn fh_current_handle(rt: &mut Runtime) -> Result<ObjectRef, RuntimeError> {
    match rt.current_this() {
        Value::Object(handle)
            if matches!(
                rt.object_get(handle, "__cruft_file_handle__"),
                Value::Boolean(true)
            ) =>
        {
            Ok(handle)
        }
        _ => Err(crate::node_stubs::node_code_error(
            rt,
            "Error",
            "ERR_INTERNAL_ASSERTION",
            "handle must be an instance of FileHandle",
        )),
    }
}

fn fh_closed_error(rt: &mut Runtime, syscall: &str) -> RuntimeError {
    RuntimeError::Thrown(fs_error_object_full(
        rt,
        "EBADF",
        "The FileHandle has been closed",
        Some(syscall),
        None,
    ))
}

fn fh_begin_operation(rt: &mut Runtime) {
    let Value::Object(handle) = rt.current_this() else {
        return;
    };
    rt.set_engine_sentinel(handle, "__cruft_filehandle_busy", Value::Boolean(true));
    rt.enqueue_microtask_rooted("FileHandle operation lease", vec![handle], move |rt| {
        rt.set_engine_sentinel(handle, "__cruft_filehandle_busy", Value::Boolean(false));
        Ok(())
    });
}

fn fh_call_fs_sync(
    rt: &mut Runtime,
    name: &str,
    syscall: &str,
    call_args: Vec<Value>,
) -> Result<Value, RuntimeError> {
    let handle = fh_current_handle(rt)?;
    fh_call_fs_sync_on_handle(rt, handle, name, syscall, call_args)
}

fn fh_call_fs_sync_on_handle(
    rt: &mut Runtime,
    handle: ObjectRef,
    name: &str,
    syscall: &str,
    mut call_args: Vec<Value>,
) -> Result<Value, RuntimeError> {
    if matches!(
        rt.object_get(handle, "__cruft_filehandle_closed"),
        Value::Boolean(true)
    ) {
        return Err(fh_closed_error(rt, syscall));
    }
    if matches!(
        rt.object_get(handle, "__cruft_filehandle_transferred"),
        Value::Boolean(true)
    ) {
        return Err(RuntimeError::Thrown(fs_error_object_full(
            rt,
            "EBADF",
            "The FileHandle has been transferred",
            Some(syscall),
            None,
        )));
    }
    if matches!(
        name,
        "ftruncateSync"
            | "fchmodSync"
            | "fchownSync"
            | "fsyncSync"
            | "fdatasyncSync"
            | "futimesSync"
    ) {
        if let Value::String(path) = rt.object_get(handle, "__cruft_fh_path") {
            check_fs(rt, caps::FsOp::Write(path.as_str().into()))?;
        }
    }
    let fd = rt.read_property(handle, "fd")?;
    let fs_global = match rt.global_get("fs") {
        Value::Object(id) => id,
        _ => return Ok(Value::Undefined),
    };
    let f = rt.object_get(fs_global, name);
    let mut a = vec![fd];
    a.append(&mut call_args);
    rt.call_function(f, Value::Object(fs_global), a)
}

fn fs_option_abort_signal(
    rt: &mut Runtime,
    args: &[Value],
    index: usize,
) -> Result<Option<ObjectRef>, RuntimeError> {
    let Some(Value::Object(options)) = args.get(index) else {
        return Ok(None);
    };
    let signal = rt.spec_get(&Value::Object(*options), "signal")?;
    let Value::Object(signal) = signal else {
        if matches!(signal, Value::Undefined) {
            return Ok(None);
        }
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"options.signal\" property must be an instance of AbortSignal",
        ));
    };
    let add_event_listener = rt.spec_get(&Value::Object(signal), "addEventListener")?;
    if !rt.is_callable(&add_event_listener) {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"options.signal\" property must be an instance of AbortSignal",
        ));
    }
    Ok(Some(signal))
}

fn fh_read_call_args(
    rt: &mut Runtime,
    args: &[Value],
) -> Result<(Vec<Value>, Value), RuntimeError> {
    match args.first() {

        None | Some(Value::Null) => {
            let buffer = crate::node_stubs::intrinsic_buffer_from_bytes(rt, &[0; 16_384]);
            let mut call_args = args.to_vec();
            if call_args.is_empty() {
                call_args.push(buffer.clone());
            } else {
                call_args[0] = buffer.clone();
            }
            Ok((call_args, buffer))
        }
        Some(Value::Object(buffer)) if rt.typed_array_view_bytes(*buffer).is_some() => {
            let mut call_args = args.to_vec();

            if matches!(call_args.get(2), Some(Value::Null)) {
                call_args[2] = Value::Undefined;
            }
            Ok((call_args, Value::Object(*buffer)))
        }
        Some(Value::Object(options)) => {
            let buffer = read_stream_option(rt, *options, "buffer")?;
            let offset = read_stream_option(rt, *options, "offset")?;
            let length = match read_stream_option(rt, *options, "length")? {
                Value::Null => Value::Undefined,
                value => value,
            };
            let position = read_stream_option(rt, *options, "position")?;
            Ok((vec![buffer.clone(), offset, length, position], buffer))
        }
        Some(_) => Ok((args.to_vec(), args[0].clone())),
    }
}

fn fh_settle(rt: &mut Runtime, p: ObjectRef, r: Result<Value, RuntimeError>) {
    match r {
        Ok(v) => resolve_promise(rt, p, v),
        Err(RuntimeError::Thrown(v)) => reject_promise(rt, p, v),
        Err(e) => {
            let msg = match &e {
                RuntimeError::TypeError(m)
                | RuntimeError::RangeError(m)
                | RuntimeError::ReferenceError(m) => m.clone(),
                _ => format!("{e:?}"),
            };
            reject_promise(
                rt,
                p,
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(msg))),
            );
        }
    }
}

#[derive(Clone, Copy)]
enum PathCloseOperation {
    WriteFile,
    Truncate,
}

fn path_close_roots(out: ObjectRef, values: &[Value]) -> Vec<ObjectRef> {
    let mut roots = vec![out];
    roots.extend(values.iter().filter_map(|value| match value {
        Value::Object(object) => Some(*object),
        _ => None,
    }));
    roots
}

fn path_close_aggregate_error(
    rt: &mut Runtime,
    operation_error: Value,
    close_error: Value,
) -> Value {
    let errors = rt.alloc_object(Object::new_array());
    rt.object_set(errors, "0".into(), operation_error.clone());
    rt.object_set(errors, "1".into(), close_error);
    rt.object_set(errors, "length".into(), Value::Number(2.0));
    let aggregate = rt
        .construct(rt.global_get("AggregateError"), vec![Value::Object(errors)])
        .unwrap_or(operation_error.clone());
    if let Value::Object(aggregate_object) = aggregate {
        let code = match &operation_error {
            Value::Object(operation_object) => rt.object_get(*operation_object, "code"),
            _ => Value::Undefined,
        };
        if !matches!(code, Value::Undefined) {
            rt.object_set(aggregate_object, "code".into(), code);
        }
        Value::Object(aggregate_object)
    } else {
        aggregate
    }
}

fn path_close_after_operation(
    rt: &mut Runtime,
    out: ObjectRef,
    handle: ObjectRef,
    operation: Result<Value, Value>,
) -> Result<(), RuntimeError> {
    let close = rt.object_get(handle, "close");
    let close_result = match rt.call_function(close, Value::Object(handle), Vec::new()) {
        Ok(value) => value,
        Err(error) => {
            let close_error = fs_error_from_runtime(rt, error);
            match operation {
                Ok(_) => reject_promise(rt, out, close_error),
                Err(operation_error) => {
                    let error = path_close_aggregate_error(rt, operation_error, close_error);
                    reject_promise(rt, out, error);
                }
            }
            return Ok(());
        }
    };
    let _close_result_root = rt.push_temporary_value_roots(&[close_result.clone()]);
    let close_promise = rt.promise_resolve_via(&close_result)?;
    let _close_promise_root = rt.push_temporary_value_roots(&[close_promise.clone()]);
    let fulfilled_operation = operation.clone();
    let on_close_fulfilled = make_callable_rooted(
        rt,
        "fs.promises path close fulfilled",
        path_close_roots(
            out,
            match &fulfilled_operation {
                Ok(value) | Err(value) => std::slice::from_ref(value),
            },
        ),
        move |rt, _args| {
            match &fulfilled_operation {
                Ok(value) => resolve_promise(rt, out, value.clone()),
                Err(error) => reject_promise(rt, out, error.clone()),
            }
            Ok(Value::Undefined)
        },
    );
    let rejected_operation = operation;
    let mut rejected_roots = path_close_roots(
        out,
        match &rejected_operation {
            Ok(value) | Err(value) => std::slice::from_ref(value),
        },
    );
    let on_close_rejected = make_callable_rooted(
        rt,
        "fs.promises path close rejected",
        {

            rejected_roots.shrink_to_fit();
            rejected_roots
        },
        move |rt, args| {
            let close_error = args.first().cloned().unwrap_or(Value::Undefined);
            match &rejected_operation {
                Ok(_) => reject_promise(rt, out, close_error),
                Err(operation_error) => {
                    let error =
                        path_close_aggregate_error(rt, operation_error.clone(), close_error);
                    reject_promise(rt, out, error);
                }
            }
            Ok(Value::Undefined)
        },
    );
    let _ = rt.promise_then_via(&[
        close_promise,
        Value::Object(on_close_fulfilled),
        Value::Object(on_close_rejected),
    ])?;
    Ok(())
}

fn path_close_run(
    rt: &mut Runtime,
    promises: ObjectRef,
    open: Value,
    path: Value,
    flags: Value,
    mode: Value,
    operation: PathCloseOperation,
    operation_args: Vec<Value>,
) -> Result<Value, RuntimeError> {
    let out = new_promise(rt);
    let _out_root = rt.push_temporary_value_roots(&[Value::Object(out)]);
    let opened = match rt.call_function(open, Value::Object(promises), vec![path, flags, mode]) {
        Ok(value) => value,
        Err(error) => {
            let error = fs_error_from_runtime(rt, error);
            reject_promise(rt, out, error);
            return Ok(Value::Object(out));
        }
    };
    let _opened_root = rt.push_temporary_value_roots(&[opened.clone()]);
    let open_promise = rt.promise_resolve_via(&opened)?;
    let _open_promise_root = rt.push_temporary_value_roots(&[open_promise.clone()]);
    let mut open_roots = path_close_roots(out, &operation_args);
    let on_open = make_callable_rooted(
        rt,
        "fs.promises path open",
        {
            open_roots.shrink_to_fit();
            open_roots
        },
        move |rt, args| {
            let Some(Value::Object(handle)) = args.first() else {
                reject_promise(rt, out, Value::Undefined);
                return Ok(Value::Undefined);
            };
            let handle = *handle;
            let method = match operation {
                PathCloseOperation::WriteFile => "writeFile",
                PathCloseOperation::Truncate => "truncate",
            };
            let result = rt.call_function(
                rt.object_get(handle, method),
                Value::Object(handle),
                operation_args.clone(),
            );
            let operation_promise = match result {
                Ok(value) => rt.promise_resolve_via(&value)?,
                Err(error) => {
                    let error = fs_error_from_runtime(rt, error);
                    path_close_after_operation(rt, out, handle, Err(error))?;
                    return Ok(Value::Undefined);
                }
            };
            let on_operation_fulfilled = make_callable_rooted(
                rt,
                "fs.promises path operation fulfilled",
                vec![out, handle],
                move |rt, values| {
                    path_close_after_operation(
                        rt,
                        out,
                        handle,
                        Ok(values.first().cloned().unwrap_or(Value::Undefined)),
                    )?;
                    Ok(Value::Undefined)
                },
            );
            let on_operation_rejected = make_callable_rooted(
                rt,
                "fs.promises path operation rejected",
                vec![out, handle],
                move |rt, values| {
                    path_close_after_operation(
                        rt,
                        out,
                        handle,
                        Err(values.first().cloned().unwrap_or(Value::Undefined)),
                    )?;
                    Ok(Value::Undefined)
                },
            );
            let _ = rt.promise_then_via(&[
                operation_promise,
                Value::Object(on_operation_fulfilled),
                Value::Object(on_operation_rejected),
            ])?;
            Ok(Value::Undefined)
        },
    );
    let on_open_rejected = make_callable_rooted(
        rt,
        "fs.promises path open rejected",
        vec![out],
        move |rt, args| {
            reject_promise(rt, out, args.first().cloned().unwrap_or(Value::Undefined));
            Ok(Value::Undefined)
        },
    );
    let _ = rt.promise_then_via(&[
        open_promise,
        Value::Object(on_open),
        Value::Object(on_open_rejected),
    ])?;
    Ok(Value::Object(out))
}

fn path_close_is_explicit_handle_or_fd(rt: &mut Runtime, value: &Value) -> bool {
    matches!(value, Value::Number(_))
        || matches!(
            value,
            Value::Object(object)
                if rt.is_callable(&rt.object_get(*object, "close"))
                    && (rt.is_callable(&rt.object_get(*object, "readFile"))
                        || rt.is_callable(&rt.object_get(*object, "writeFile")))
        )
}

pub(crate) fn make_file_handle_for_fd(rt: &mut Runtime, fd: f64, path: String) -> ObjectRef {
    let handle = new_object(rt);
    let _handle_root = rt.push_temporary_value_roots(&[Value::Object(handle)]);
    link_fs_class_prototype(rt, handle, "FileHandle");
    install_fs_emitter(rt, handle);
    rt.object_set(handle, "__cruft_fd".into(), Value::Number(fd));
    rt.set_engine_sentinel(handle, "__cruft_file_handle__", Value::Boolean(true));
    rt.object_set(
        handle,
        "__cruft_fh_path".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(path))),
    );
    register_method(rt, handle, "stat", |rt, args| {
        let p = new_promise(rt);
        let this = match fh_current_handle(rt) {
            Ok(handle) => handle,
            Err(error) => {
                fh_settle(rt, p, Err(error));
                return Ok(Value::Object(p));
            }
        };
        if fh_is_closed(rt) {
            let error = fh_closed_error(rt, "fstat");
            fh_settle(rt, p, Err(error));
            return Ok(Value::Object(p));
        }
        let fd = rt.object_get(this, "__cruft_fd");
        let Value::Object(fs) = rt.global_get("fs") else {
            return Ok(Value::Object(p));
        };
        let mut fstat_args = vec![fd];
        fstat_args.extend_from_slice(args);
        let result = rt.call_function(
            rt.object_get(fs, "fstatSync"),
            Value::Object(fs),
            fstat_args,
        );
        fh_settle(rt, p, result);
        Ok(Value::Object(p))
    });
    register_method(rt, handle, "close", |rt, _args| {
        let p = new_promise(rt);
        fh_begin_operation(rt);
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Object(p));
        };
        if matches!(
            rt.object_get(this, "__cruft_filehandle_closed"),
            Value::Boolean(true)
        ) {
            resolve_promise(rt, p, Value::Undefined);
            return Ok(Value::Object(p));
        }
        let Value::Object(fs) = rt.global_get("fs") else {
            return Ok(Value::Object(p));
        };
        let result = rt.call_function(
            rt.object_get(fs, "closeSync"),
            Value::Object(fs),
            vec![rt.object_get(this, "__cruft_fd")],
        );
        match result {
            Ok(value) => {
                if let Value::Object(controller) =
                    rt.object_get(this, "__cruft_filehandle_webstream_controller")
                {
                    let close = rt.object_get(controller, "close");
                    if rt.is_callable(&close) {
                        let _ = rt.call_function(close, Value::Object(controller), Vec::new());
                    }
                }
                rt.object_set(this, "__cruft_fd".into(), Value::Number(-1.0));
                rt.set_engine_sentinel(this, "__cruft_filehandle_closed", Value::Boolean(true));
                resolve_promise(rt, p, value);
                fs_emit(rt, this, "close", Vec::new());
            }
            Err(error) => fh_settle(rt, p, Err(error)),
        }
        Ok(Value::Object(p))
    });
    let close = rt.object_get(handle, "close");
    rt.object_set(handle, "@@asyncDispose".into(), close.clone());
    if let Value::Object(symbol_ctor) = rt.global_get("Symbol") {
        if let Value::Symbol(symbol) = rt.object_get(symbol_ctor, "asyncDispose") {
            rt.obj_mut(handle).dict_mut().insert(
                PropertyKey::Symbol(symbol),
                PropertyDescriptor {
                    value: close,
                    writable: true,
                    enumerable: false,
                    configurable: true,
                    getter: None,
                    setter: None,
                },
            );
        }
    }
    install_filehandle_methods(rt, handle);
    handle
}

fn install_filehandle_methods(rt: &mut Runtime, handle: ObjectRef) {

    for (method, sync_fn) in [
        ("truncate", "ftruncateSync"),
        ("chmod", "fchmodSync"),
        ("chown", "fchownSync"),
        ("sync", "fsyncSync"),
        ("datasync", "fdatasyncSync"),
        ("utimes", "futimesSync"),
    ] {
        let sync_fn = sync_fn.to_string();
        let method_name = method.to_string();
        register_method(rt, handle, method, move |rt, args| {
            let p = new_promise(rt);
            let r = fh_call_fs_sync(rt, &sync_fn, &method_name, args.to_vec());
            fh_settle(rt, p, r);
            Ok(Value::Object(p))
        });
    }

    register_method(rt, handle, "appendFile", |rt, args| {
        let p = new_promise(rt);
        let handle = match rt.current_this() {
            Value::Object(handle) => handle,
            _ => return Ok(Value::Object(p)),
        };
        let signal = match fs_option_abort_signal(rt, args, 1) {
            Ok(signal) => signal,
            Err(error) => {
                fh_settle(rt, p, Err(error));
                return Ok(Value::Object(p));
            }
        };
        let call_args = args.to_vec();
        let mut roots = vec![handle, p];
        roots.extend(call_args.iter().filter_map(|value| match value {
            Value::Object(object) => Some(*object),
            _ => None,
        }));
        if let Some(signal) = signal {
            roots.push(signal);
        }
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "FileHandle.appendFile completion",
            roots,
            move |rt| {
                if let Some(signal) = signal {
                    if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
                        let cause = rt.object_get(signal, "reason");
                        let error = fs_abort_error(rt, cause);
                        reject_promise(rt, p, error);
                        return Ok(());
                    }
                }
                let result = fh_call_fs_sync_on_handle(
                    rt,
                    handle,
                    "appendFileSync",
                    "appendFile",
                    call_args,
                );
                fh_settle(rt, p, result);
                Ok(())
            },
        );
        Ok(Value::Object(p))
    });

    register_method(rt, handle, "writeFile", |rt, args| {
        let p = new_promise(rt);
        let handle = match rt.current_this() {
            Value::Object(handle) => handle,
            _ => return Ok(Value::Object(p)),
        };
        let signal = match fs_option_abort_signal(rt, args, 1) {
            Ok(signal) => signal,
            Err(error) => {
                fh_settle(rt, p, Err(error));
                return Ok(Value::Object(p));
            }
        };
        let call_args = args.to_vec();
        let mut roots = vec![handle, p];
        roots.extend(call_args.iter().filter_map(|value| match value {
            Value::Object(object) => Some(*object),
            _ => None,
        }));
        if let Some(signal) = signal {
            roots.push(signal);
        }
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "FileHandle.writeFile completion",
            roots,
            move |rt| {
                if let Some(signal) = signal {
                    if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
                        let cause = rt.object_get(signal, "reason");
                        let error = fs_abort_error(rt, cause);
                        reject_promise(rt, p, error);
                        return Ok(());
                    }
                }
                let result =
                    fh_call_fs_sync_on_handle(rt, handle, "writeFileSync", "writeFile", call_args);
                fh_settle(rt, p, result);
                Ok(())
            },
        );
        Ok(Value::Object(p))
    });

    const FILEHANDLE_WRITEFILE_ITERABLE_JS: &str = r#"
(() => {
  globalThis.__cruft_filehandle_install_writefile_iterable = function install(handle) {
    const raw = handle.writeFile;
    const byteLike = (value) => typeof value === 'string' || value instanceof Uint8Array ||
      ArrayBuffer.isView(value) || value instanceof ArrayBuffer;
    const iterable = (value) => value && typeof value === 'object' &&
      (typeof value[Symbol.iterator] === 'function' || typeof value[Symbol.asyncIterator] === 'function');
    const invalid = () => {
      const error = new TypeError('The "data" argument must be of type string or an instance of Buffer, TypedArray, or DataView. Received an instance of Object');
      error.code = 'ERR_INVALID_ARG_TYPE'; return error;
    };
    const aborted = () => {
      const error = new Error('The operation was aborted');
      error.name = 'AbortError'; error.code = 'ABORT_ERR'; return error;
    };
    handle.writeFile = function writeFile(data, options) {
      if (!iterable(data) || byteLike(data)) return raw.call(this, data, options);
      const encoding = typeof options === 'string' ? options : options && options.encoding;
      const signal = options && typeof options === 'object' ? options.signal : undefined;
      const target = this;
      return (async function() {
        if (signal && signal.aborted) throw aborted();
        // Whole-file writes are asynchronous admission points. Yield once so
        // an already queued next-tick cancellation can win before a sync
        // iterable drains into descriptor writes.
        await new Promise((resolve) => process.nextTick(resolve));
        if (signal && signal.aborted) throw aborted();
        for await (const chunk of data) {
          if (signal && signal.aborted) throw aborted();
          if (!byteLike(chunk)) throw invalid();
          const bytes = typeof chunk === 'string' ? Buffer.from(chunk, encoding) : chunk;
          await target.write(bytes);
        }
        if (signal && signal.aborted) throw aborted();
      })();
    };
  };
})();
"#;
    let _ = rt.run_script(
        FILEHANDLE_WRITEFILE_ITERABLE_JS,
        "cruft:internal/filehandle-writefile-iterable.js",
    );
    rt.set_global_property_enumerable("__cruft_filehandle_install_writefile_iterable", false);
    let installer = rt.global_get("__cruft_filehandle_install_writefile_iterable");
    if rt.is_callable(&installer) {
        let _ = rt.call_function(installer, Value::Undefined, vec![Value::Object(handle)]);
    }

    for (method, sync_fn, count_key) in [
        ("read", "readSync", "bytesRead"),
        ("write", "writeSync", "bytesWritten"),
    ] {
        let sync_fn = sync_fn.to_string();
        let method_name = method.to_string();
        let count_key = count_key.to_string();
        register_method(rt, handle, method, move |rt, args| {
            let p = new_promise(rt);
            let call = if method_name == "read" && fh_is_closed(rt) {
                Err(fh_closed_error(rt, "read"))
            } else if method_name == "read" {
                fh_read_call_args(rt, args)
            } else if matches!(args.first(), Some(Value::String(_))) {

                let encoding = match args.get(2) {
                    Some(Value::String(encoding)) => Some(encoding.as_str()),
                    _ => None,
                };
                if let (Some(encoding), Some(Value::String(text))) = (encoding, args.first()) {
                    if encoding.eq_ignore_ascii_case("hex") && text.len() % 2 != 0 {
                        return Err(crate::node_stubs::node_code_error(
                            rt,
                            "TypeError",
                            "ERR_INVALID_ARG_VALUE",
                            &format!(
                                "The 'encoding' is invalid for data of length {}",
                                text.len()
                            ),
                        ));
                    }
                }
                required_fs_write_data_bytes(rt, args.first(), encoding, "buffer", "write").map(
                    |bytes| {
                        let length = bytes.len();
                        let buffer = crate::node_stubs::intrinsic_buffer_from_bytes(rt, &bytes);
                        let position = args.get(1).cloned().unwrap_or(Value::Undefined);
                        (
                            vec![
                                buffer.clone(),
                                Value::Number(0.0),
                                Value::Number(length as f64),
                                position,
                            ],
                            buffer,
                        )
                    },
                )
            } else {
                Ok((
                    args.to_vec(),
                    args.first().cloned().unwrap_or(Value::Undefined),
                ))
            };
            let r = call
                .and_then(|(call_args, buffer)| {
                    if method_name == "read" && call_args.is_empty() {
                        return Ok((Value::Number(0.0), buffer));
                    }
                    fh_call_fs_sync(rt, &sync_fn, &method_name, call_args)
                        .map(|count| (count, buffer))
                })
                .map(|(count, buffer)| {
                    let out = new_object(rt);
                    rt.object_set(out, count_key.clone().into(), count);
                    rt.object_set(out, "buffer".into(), buffer.clone());
                    Value::Object(out)
                });
            fh_settle(rt, p, r);
            Ok(Value::Object(p))
        });
    }

    register_method(rt, handle, "readv", |rt, args| {
        let p = new_promise(rt);
        let buffers = args.first().cloned().unwrap_or(Value::Undefined);
        let r = fh_call_fs_sync(rt, "readvSync", "readv", args.to_vec()).map(|count| {
            let out = new_object(rt);
            rt.object_set(out, "bytesRead".into(), count);
            rt.object_set(out, "buffers".into(), buffers);
            Value::Object(out)
        });
        fh_settle(rt, p, r);
        Ok(Value::Object(p))
    });

    register_method(rt, handle, "writev", |rt, args| {
        let p = new_promise(rt);
        let buffers = args.first().cloned().unwrap_or(Value::Undefined);
        let r = fh_call_fs_sync(rt, "writevSync", "writev", args.to_vec()).map(|count| {
            let out = new_object(rt);
            rt.object_set(out, "bytesWritten".into(), count);
            rt.object_set(out, "buffers".into(), buffers);
            Value::Object(out)
        });
        fh_settle(rt, p, r);
        Ok(Value::Object(p))
    });

    const FILEHANDLE_PULL_BRIDGE_JS: &str = r#"
(() => {
  globalThis.__cruft_filehandle_pull_bridge = function pullBridge(handle, ...values) {
    if (!process.execArgv.includes('--experimental-stream-iter')) {
      const error = new Error('stream/iter requires --experimental-stream-iter');
      error.code = 'ERR_STREAM_ITER_MISSING_FLAG';
      throw error;
    }
    let options = {};
    if (values.length && values[values.length - 1] &&
        typeof values[values.length - 1] === 'object' &&
        typeof values[values.length - 1] !== 'function' &&
        typeof values[values.length - 1].transform !== 'function') {
      options = values.pop();
    }
    const invalidType = (name) => {
      const error = new TypeError(`The "${name}" option must be of type number`);
      error.code = 'ERR_INVALID_ARG_TYPE'; return error;
    };
    const invalidRange = (name) => {
      const error = new RangeError(`The "${name}" option is out of range`);
      error.code = 'ERR_OUT_OF_RANGE'; return error;
    };
    const integerOption = (name, fallback) => {
      const value = options[name];
      if (value === undefined) return fallback;
      if (typeof value !== 'number') throw invalidType(name);
      if (!Number.isInteger(value) || value < 0) throw invalidRange(name);
      return value;
    };
    if (options.autoClose !== undefined && typeof options.autoClose !== 'boolean') {
      const error = new TypeError('The "autoClose" option must be of type boolean');
      error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
    if (options.signal !== undefined && (!options.signal ||
        typeof options.signal.addEventListener !== 'function' ||
        typeof options.signal.aborted !== 'boolean')) {
      const error = new TypeError('The "signal" option must be an AbortSignal');
      error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
    const start = integerOption('start', undefined);
    const limit = integerOption('limit', Infinity);
    const chunkSize = integerOption('chunkSize', 16 * 1024);
    if (chunkSize === 0) throw invalidRange('chunkSize');
    if (handle.__cruft_filehandle_pull_active) {
      const error = new Error('The FileHandle is locked');
      error.code = 'ERR_INVALID_STATE'; throw error;
    }
    handle.__cruft_filehandle_pull_active = true;
    const source = async function*() {
      let remaining = limit;
      let position = start;
      while (remaining > 0) {
        const width = Math.min(chunkSize, remaining);
        const buffer = Buffer.alloc(width);
        const result = await handle.read(buffer, 0, width, position);
        if (!result.bytesRead) return;
        if (position !== undefined) position += result.bytesRead;
        remaining -= result.bytesRead;
        yield [result.bytesRead === width ? buffer : buffer.subarray(0, result.bytesRead)];
      }
    };
    const streamIterPull = globalThis.__cruft_stream_iter_pull;
    if (typeof streamIterPull !== 'function') {
      handle.__cruft_filehandle_pull_active = false;
      throw new Error('stream/iter pull substrate is unavailable');
    }
    const pullArgs = [source(), ...values];
    if (options.signal !== undefined) pullArgs.push({ signal: options.signal });
    const pulled = streamIterPull(...pullArgs);
    return (async function*() {
      try {
        for await (const batch of pulled) yield batch;
      } finally {
        handle.__cruft_filehandle_pull_active = false;
        if (options.autoClose) await handle.close();
      }
    })();
  };
})();
"#;
    let _ = rt.run_script(
        FILEHANDLE_PULL_BRIDGE_JS,
        "cruft:internal/filehandle-pull.js",
    );
    rt.set_global_property_enumerable("__cruft_filehandle_pull_bridge", false);
    register_method(rt, handle, "pull", |rt, args| {
        let handle = fh_current_handle(rt)?;
        if fh_is_closed(rt) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "Error",
                "ERR_INVALID_STATE",
                "The FileHandle is closed",
            ));
        }
        let bridge = rt.global_get("__cruft_filehandle_pull_bridge");
        if !rt.is_callable(&bridge) {
            return Err(RuntimeError::TypeError(
                "FileHandle pull substrate is unavailable".into(),
            ));
        }
        let mut bridge_args = vec![Value::Object(handle)];
        bridge_args.extend_from_slice(args);
        rt.call_function(bridge, Value::Undefined, bridge_args)
    });
    const FILEHANDLE_PULLSYNC_BRIDGE_JS: &str = r#"
(() => {
  globalThis.__cruft_filehandle_pullsync_bridge = function pullSyncBridge(handle, ...values) {
    if (!process.execArgv.includes('--experimental-stream-iter')) {
      const error = new Error('stream/iter requires --experimental-stream-iter'); error.code = 'ERR_STREAM_ITER_MISSING_FLAG'; throw error;
    }
    let options = {};
    if (values.length && values[values.length - 1] && typeof values[values.length - 1] === 'object' && typeof values[values.length - 1] !== 'function' && typeof values[values.length - 1].transform !== 'function') options = values.pop();
    const type = (name) => { const error = new TypeError(`The "${name}" option must be of type number`); error.code = 'ERR_INVALID_ARG_TYPE'; return error; };
    const range = (name) => { const error = new RangeError(`The "${name}" option is out of range`); error.code = 'ERR_OUT_OF_RANGE'; return error; };
    const integer = (name, fallback) => { const value = options[name]; if (value === undefined) return fallback; if (typeof value !== 'number') throw type(name); if (!Number.isInteger(value) || value < 0) throw range(name); return value; };
    if (options.autoClose !== undefined && typeof options.autoClose !== 'boolean') { const error = new TypeError('The "autoClose" option must be of type boolean'); error.code = 'ERR_INVALID_ARG_TYPE'; throw error; }
    const start = integer('start', undefined), limit = integer('limit', Infinity), chunkSize = integer('chunkSize', 16 * 1024);
    if (chunkSize === 0) throw range('chunkSize');
    if (handle.__cruft_filehandle_closed) throw new Error('The FileHandle is closed');
    if (handle.__cruft_filehandle_pull_active) { const error = new Error('The FileHandle is locked'); error.code = 'ERR_INVALID_STATE'; throw error; }
    handle.__cruft_filehandle_pull_active = true;
    const close = () => { if (options.autoClose && !handle.__cruft_filehandle_closed) { fs.closeSync(handle.fd); handle.__cruft_fd = -1; handle.__cruft_filehandle_closed = true; } };
    const source = {
      *[Symbol.iterator]() {
        let remaining = limit, position = start;
        try {
          while (remaining > 0) {
            const width = Math.min(chunkSize, remaining), buffer = Buffer.alloc(width);
            const count = fs.readSync(handle.fd, buffer, 0, width, position);
            if (!count) return;
            if (position !== undefined) position += count;
            remaining -= count;
            yield [count === width ? buffer : buffer.subarray(0, count)];
          }
        } finally { handle.__cruft_filehandle_pull_active = false; close(); }
      },
    };
    const pullSync = globalThis.stream_iter && globalThis.stream_iter.pullSync;
    if (typeof pullSync !== 'function') { handle.__cruft_filehandle_pull_active = false; throw new Error('stream/iter pullSync substrate is unavailable'); }
    return pullSync(source, ...values);
  };
})();
"#;
    let _ = rt.run_script(
        FILEHANDLE_PULLSYNC_BRIDGE_JS,
        "cruft:internal/filehandle-pullsync.js",
    );
    rt.set_global_property_enumerable("__cruft_filehandle_pullsync_bridge", false);
    register_method(rt, handle, "pullSync", |rt, args| {
        let handle = fh_current_handle(rt)?;
        let bridge = rt.global_get("__cruft_filehandle_pullsync_bridge");
        if !rt.is_callable(&bridge) {
            return Err(RuntimeError::TypeError(
                "FileHandle pullSync substrate is unavailable".into(),
            ));
        }
        let mut bridge_args = vec![Value::Object(handle)];
        bridge_args.extend_from_slice(args);
        rt.call_function(bridge, Value::Undefined, bridge_args)
    });

    const FILEHANDLE_WRITER_BRIDGE_JS: &str = r#"
(() => {
  globalThis.__cruft_filehandle_writer_bridge = function writerBridge(handle, options = {}) {
    if (!process.execArgv.includes('--experimental-stream-iter')) {
      const error = new Error('stream/iter requires --experimental-stream-iter');
      error.code = 'ERR_STREAM_ITER_MISSING_FLAG'; throw error;
    }
    if (handle.__cruft_filehandle_closed) throw new Error('The FileHandle is closed');
    if (handle.__cruft_filehandle_pull_active) throw new Error('The FileHandle is locked');
    if (options === null || typeof options !== 'object') {
      const error = new TypeError('The "options" argument must be of type object');
      error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
    const type = (name) => { const error = new TypeError(`The "${name}" option must be of type number`); error.code = 'ERR_INVALID_ARG_TYPE'; return error; };
    const range = (name) => { const error = new RangeError(`The "${name}" option is out of range`); error.code = 'ERR_OUT_OF_RANGE'; return error; };
    const integer = (name, fallback) => {
      const value = options[name]; if (value === undefined) return fallback;
      if (typeof value !== 'number') throw type(name);
      if (!Number.isInteger(value) || value < 0) throw range(name);
      return value;
    };
    if (options.autoClose !== undefined && typeof options.autoClose !== 'boolean') {
      const error = new TypeError('The "autoClose" option must be of type boolean'); error.code = 'ERR_INVALID_ARG_TYPE'; throw error;
    }
    const start = integer('start', undefined);
    const limit = integer('limit', Infinity);
    const chunkSize = integer('chunkSize', 131072);
    handle.__cruft_filehandle_pull_active = true;
    let position = start, total = 0, state = 'open', pending = 0, failure;
    let tail = Promise.resolve(), endPromise;
    const abortError = () => { const error = new Error('The operation was aborted'); error.name = 'AbortError'; error.code = 'ABORT_ERR'; return error; };
    const closedError = () => { const error = new TypeError(`Invalid state: The writer is ${state === 'closing' ? 'closing' : 'closed'}`); error.code = 'ERR_INVALID_STATE'; return error; };
    const invalidArgument = (message) => { const error = new TypeError(message); error.code = 'ERR_INVALID_ARG_TYPE'; return error; };
    const dictionary = (value) => {
      if (value === null || value === undefined) return {};
      if (typeof value !== 'object' && typeof value !== 'function') throw invalidArgument('options cannot be converted to a dictionary');
      return value;
    };
    const typedArrayTag = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Uint8Array.prototype), Symbol.toStringTag).get;
    const bytes = (value) => {
      if (typeof value === 'object' && value !== null && typedArrayTag.call(value) === 'Uint8Array') return value;
      if (typeof value === 'symbol') throw invalidArgument('chunk is a Symbol and cannot be converted to a string.');
      return Buffer.from(`${value}`);
    };
    const sequence = (values) => {
      if (values === null || (typeof values !== 'object' && typeof values !== 'function') || typeof values[Symbol.iterator] !== 'function') {
        throw invalidArgument('chunks cannot be converted to sequence.');
      }
      return Array.from(values, bytes);
    };
    const unlock = () => { handle.__cruft_filehandle_pull_active = false; };
    const finishClose = () => {
      if (!options.autoClose || handle.__cruft_filehandle_closed) return;
      fs.closeSync(handle.fd); handle.__cruft_fd = -1; handle.__cruft_filehandle_closed = true;
    };
    const writeNow = (value) => {
      if (state === 'errored') throw failure;
      if (state === 'closed') throw closedError();
      value = bytes(value);
      if (value.length > chunkSize || value.length > limit - total) return false;
      const written = fs.writeSync(handle.fd, value, 0, value.length, position);
      if (position !== undefined) position += written;
      total += written;
      return written === value.length;
    };
    const limitError = () => { const error = new RangeError('The write exceeds the configured limit'); error.code = 'ERR_OUT_OF_RANGE'; return error; };
    const endNow = () => {
      if (state === 'errored') throw failure;
      if (state === 'closed') return total;
      state = 'closed'; unlock(); finishClose(); return total;
    };
    // The serialization tail never adopts the caller's promise: ignored failed
    // writes must still be observable as unhandled rejections by the caller.
    const enqueue = (operation) => new Promise((resolve, reject) => {
      pending++;
      tail = tail.then(() => {
        try { if (state === 'errored') throw failure; resolve(operation()); }
        catch (error) { reject(error); }
        finally { pending--; }
      });
    });
    const writeAll = (values, writeOptions) => {
      if (writeOptions.signal && writeOptions.signal.aborted) throw abortError();
      let count = 0; for (const value of values) count += value.length;
      if (count > limit - total) throw limitError();
      for (const value of values) {
        let offset = 0;
        while (offset < value.length) {
          const written = fs.writeSync(handle.fd, value, offset, Math.min(chunkSize, value.length - offset), position);
          if (written === 0) throw new Error('FileHandle writer made no progress');
          offset += written; total += written;
          if (position !== undefined) position += written;
        }
      }
    };
    const admit = (values, writeOptions) => {
      if (state !== 'open') return Promise.reject(state === 'errored' ? failure : closedError());
      if (writeOptions.signal && writeOptions.signal.aborted) return Promise.reject(abortError());
      return enqueue(() => writeAll(values, writeOptions));
    };
    const writer = {
      get desiredSize() { return state !== 'open' ? null : Math.max(0, limit - total); },
      writeSync(value) { if (pending || state !== 'open') return false; try { return writeNow(value); } catch (_) { return false; } },
      write(value, writeOptions) {
        value = bytes(value);
        writeOptions = dictionary(writeOptions);
        return admit([value], writeOptions);
      },
      writevSync(values) {
        if (pending || state !== 'open') return false;
        try {
          values = sequence(values);
          let count = 0; for (const value of values) count += value.length;
          if (count > limit - total || count > chunkSize) return false;
          for (const value of values) if (!writeNow(value)) return false;
          return true;
        } catch (_) { return false; }
      },
      writev(values, writeOptions) {
        values = sequence(values);
        writeOptions = dictionary(writeOptions);
        return admit(values, writeOptions);
      },
      endSync() { if (pending || state === 'closing' || state === 'errored') return -1; return endNow(); },
      end(endOptions) {
        endOptions = dictionary(endOptions);
        if (state === 'errored') return Promise.reject(failure);
        if (endOptions && endOptions.signal && endOptions.signal.aborted) return Promise.reject(abortError());
        if (endPromise) return endPromise;
        if (state === 'closed') return Promise.resolve(total);
        state = 'closing';
        endPromise = enqueue(() => {
          if (endOptions.signal && endOptions.signal.aborted) { state = 'open'; endPromise = undefined; throw abortError(); }
          return endNow();
        });
        return endPromise;
      },
      fail(error) { if (state === 'open' || state === 'closing') { failure = error; state = 'errored'; unlock(); finishClose(); } },
    };
    writer[Symbol.asyncDispose] = () => {
      if (state === 'closing') return endPromise.then(() => undefined);
      if (state === 'open') writer.fail();
      return Promise.resolve();
    };
    writer[Symbol.dispose] = () => writer.fail();
    return writer;
  };
})();
"#;
    let _ = rt.run_script(
        FILEHANDLE_WRITER_BRIDGE_JS,
        "cruft:internal/filehandle-writer.js",
    );
    rt.set_global_property_enumerable("__cruft_filehandle_writer_bridge", false);
    register_method(rt, handle, "writer", |rt, args| {
        let handle = fh_current_handle(rt)?;
        let bridge = rt.global_get("__cruft_filehandle_writer_bridge");
        if !rt.is_callable(&bridge) {
            return Err(RuntimeError::TypeError(
                "FileHandle writer substrate is unavailable".into(),
            ));
        }
        let mut bridge_args = vec![Value::Object(handle)];
        bridge_args.extend_from_slice(args);
        rt.call_function(bridge, Value::Undefined, bridge_args)
    });

    register_method(rt, handle, "createReadStream", |rt, args| {
        let path = match rt.current_this() {
            Value::Object(this) => match rt.object_get(this, "__cruft_fh_path") {
                Value::String(s) => s.as_str().to_string(),
                _ => String::new(),
            },
            _ => String::new(),
        };
        Ok(Value::Object(make_read_stream(
            rt,
            path,
            args.first().cloned(),
        )?))
    });
    register_method(rt, handle, "createWriteStream", |rt, args| {
        let path = match rt.current_this() {
            Value::Object(this) => match rt.object_get(this, "__cruft_fh_path") {
                Value::String(s) => s.as_str().to_string(),
                _ => String::new(),
            },
            _ => String::new(),
        };
        Ok(Value::Object(make_write_stream(
            rt,
            Some(path),
            args.first().cloned(),
        )?))
    });

    register_method(rt, handle, "readLines", |rt, args| {
        let path = match rt.current_this() {
            Value::Object(this) => match rt.object_get(this, "__cruft_fh_path") {
                Value::String(s) => s.as_str().to_string(),
                _ => String::new(),
            },
            _ => String::new(),
        };
        let stream = make_read_stream(rt, path, args.first().cloned())?;
        let opts = new_object(rt);
        rt.object_set(opts, "input".into(), Value::Object(stream));
        rt.object_set(opts, "crlfDelay".into(), Value::Number(f64::INFINITY));

        rt.materialize_lazy_host_module("readline");
        let readline = rt.global_get("readline");
        if let Value::Object(rl) = &readline {
            let create_interface = rt.object_get(*rl, "createInterface");
            if rt.is_callable(&create_interface) {
                return rt.call_function(create_interface, readline, vec![Value::Object(opts)]);
            }
        }
        Ok(Value::Undefined)
    });

    register_method(rt, handle, "readFile", |rt, args| {
        let p = new_promise(rt);
        let handle = match rt.current_this() {
            Value::Object(handle) => handle,
            _ => return Ok(Value::Object(p)),
        };
        fh_begin_operation(rt);
        let signal = match fs_option_abort_signal(rt, args, 0) {
            Ok(signal) => signal,
            Err(error) => {
                fh_settle(rt, p, Err(error));
                return Ok(Value::Object(p));
            }
        };
        let read_options = args.first().cloned();
        let encoding = match args.first() {
            Some(Value::String(s)) => Some(s.to_string()),
            Some(Value::Object(o)) => match rt.object_get(*o, "encoding") {
                Value::String(s) => Some(s.to_string()),
                _ => None,
            },
            _ => None,
        };
        let mut roots = vec![handle, p];
        if let Some(signal) = signal {
            roots.push(signal);
        }
        if let Some(Value::Object(options)) = &read_options {
            roots.push(*options);
        }
        let worker_roots = roots.clone();
        let worker_root_key = format!("fs.filehandle.readFile.worker.{p:?}");
        let completion = make_callable_rooted(
            rt,
            "FileHandle.readFile completion",
            roots,
            move |rt, _args| {
                let result = (|| -> Result<Value, RuntimeError> {
                    if let Some(signal) = signal {
                        if matches!(
                            rt.spec_get(&Value::Object(signal), "aborted")?,
                            Value::Boolean(true)
                        ) {
                            let reason = rt.spec_get(&Value::Object(signal), "reason")?;
                            return Err(RuntimeError::Thrown(fs_abort_error(rt, reason)));
                        }
                    }
                    if matches!(
                        rt.object_get(handle, "__cruft_filehandle_transferred"),
                        Value::Boolean(true)
                    ) {
                        return Err(RuntimeError::Thrown(fs_error_object_full(
                            rt,
                            "EBADF",
                            "The FileHandle has been transferred",
                            Some("read"),
                            None,
                        )));
                    }

                    let fd = match rt.read_property(handle, "fd")? {
                        Value::Number(fd) if fd.is_finite() && fd.fract() == 0.0 => fd as i32,
                        _ => return Err(fh_closed_error(rt, "fstat")),
                    };

                    let file = match rt.node_fs_fd_get_mut(fd) {
                        Some(file) => file,
                        None => {
                            return Err(RuntimeError::Thrown(fs_error_object_full(
                                rt,
                                "EBADF",
                                "EBADF: bad file descriptor, fstat",
                                Some("fstat"),
                                None,
                            )));
                        }
                    };
                    if let Ok(metadata) = file.lock().unwrap().metadata() {
                        if let Some(error) = fs_readfile_metadata_too_large(rt, &metadata) {
                            return Err(error);
                        }
                    }
                    let inbox = rt.host_completion_inbox_handle();
                    let wake = rt.agent_wake_handle();

                    let completion_options = match &read_options {
                        Some(Value::Object(options)) => Some(*options),
                        _ => None,
                    };
                    let completion_encoding = encoding.clone();
                    rt.retain_host_roots(
                        worker_root_key.clone(),
                        worker_roots.iter().copied().map(Value::Object).collect(),
                    );
                    let root_key = worker_root_key.clone();
                    submit_fs_worker(Box::new(move || {
                        use std::io::Read as _;
                        let mut bytes = Vec::new();
                        let result = file.lock().unwrap().read_to_end(&mut bytes).map(|_| bytes);
                        let _ = Runtime::enqueue_host_completion_to(
                            &inbox,
                            Box::new(move |rt| {
                                let settled = (|| -> Result<Value, RuntimeError> {
                                    if let Some(signal) = signal {
                                        if matches!(
                                            rt.spec_get(&Value::Object(signal), "aborted")?,
                                            Value::Boolean(true)
                                        ) {
                                            let reason =
                                                rt.spec_get(&Value::Object(signal), "reason")?;
                                            return Err(RuntimeError::Thrown(fs_abort_error(
                                                rt, reason,
                                            )));
                                        }
                                    }
                                    if matches!(
                                        rt.object_get(handle, "__cruft_filehandle_transferred"),
                                        Value::Boolean(true)
                                    ) {
                                        return Err(RuntimeError::Thrown(fs_error_object_full(
                                            rt,
                                            "EBADF",
                                            "The FileHandle has been transferred",
                                            Some("read"),
                                            None,
                                        )));
                                    }
                                    let bytes =
                                        result.map_err(|error| fs_io_throw(rt, "read", error))?;
                                    let options = completion_options.map(Value::Object);
                                    readfile_value_with_caller_buffer(
                                        rt,
                                        &bytes,
                                        options.as_ref(),
                                        completion_encoding.as_deref(),
                                    )
                                })();
                                fh_settle(rt, p, settled);
                                rt.release_host_roots(&root_key);
                            }),
                        );
                        let (lock, cv) = &*wake;
                        if let Ok(mut generation) = lock.lock() {
                            *generation = generation.wrapping_add(1);
                            cv.notify_all();
                        }
                    }));
                    Ok(Value::Undefined)
                })();
                if !matches!(result, Ok(Value::Undefined)) {
                    fh_settle(rt, p, result);
                }
                Ok(Value::Undefined)
            },
        );
        let immediate = rt.global_get("setImmediate");
        if let Err(error) =
            rt.call_function(immediate, Value::Undefined, vec![Value::Object(completion)])
        {
            fh_settle(rt, p, Err(error));
        }
        Ok(Value::Object(p))
    });

    register_method(rt, handle, "readableWebStream", |rt, args| {
        let handle = match rt.current_this() {
            Value::Object(handle) => handle,
            _ => return Ok(Value::Undefined),
        };
        if fh_is_closed(rt) {
            return Err(fh_closed_error(rt, "read"));
        }
        if matches!(
            rt.object_get(handle, "__cruft_filehandle_webstream_active"),
            Value::Boolean(true)
        ) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "Error",
                "ERR_INVALID_STATE",
                "The FileHandle is already in use",
            ));
        }
        let auto_close = match args.first() {
            Some(Value::Object(options)) => match rt.object_get(*options, "autoClose") {
                Value::Boolean(value) => value,
                Value::Undefined => false,
                _ => false,
            },
            _ => false,
        };

        let fd = fh_current_fd(rt)?;
        let fs_global = match rt.global_get_binding("fs") {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let fstat = rt.object_get(fs_global, "fstatSync");
        let stats = rt.call_function(fstat, Value::Object(fs_global), vec![fd.clone()])?;
        let size = match &stats {
            Value::Object(id) => match rt.object_get(*id, "size") {
                Value::Number(n) => n,
                _ => 0.0,
            },
            _ => 0.0,
        };
        let buffer_ctor = rt.global_get_binding("Buffer");
        let alloc = match &buffer_ctor {
            Value::Object(id) => rt.object_get(*id, "alloc"),
            _ => Value::Undefined,
        };
        let buf = rt.call_function(alloc, buffer_ctor, vec![Value::Number(size)])?;
        let read_sync = rt.object_get(fs_global, "readSync");
        let bytes_read = match rt.call_function(
            read_sync,
            Value::Object(fs_global),
            vec![
                fd,
                buf.clone(),
                Value::Number(0.0),
                Value::Number(size),
                Value::Null,
            ],
        )? {
            Value::Number(n) => n,
            _ => size,
        };
        let buf = if bytes_read < size {
            let subarray = match &buf {
                Value::Object(id) => rt.object_get(*id, "subarray"),
                _ => Value::Undefined,
            };
            rt.call_function(
                subarray,
                buf,
                vec![Value::Number(0.0), Value::Number(bytes_read)],
            )?
        } else {
            buf
        };

        let source = new_object(rt);
        rt.object_set(
            source,
            "type".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from("bytes"))),
        );
        rt.object_set(source, "__chunk".into(), buf);
        rt.object_set(source, "__filehandle".into(), Value::Object(handle));
        rt.object_set(source, "__auto_close".into(), Value::Boolean(auto_close));
        register_method(rt, source, "start", |rt, args| {
            let controller = args.first().cloned().unwrap_or(Value::Undefined);
            let this = match rt.current_this() {
                Value::Object(id) => id,
                _ => return Ok(Value::Undefined),
            };
            let chunk = rt.object_get(this, "__chunk");
            if let Value::Object(cid) = &controller {
                let handle = rt.object_get(this, "__filehandle");
                if let Value::Object(handle) = handle {
                    rt.set_engine_sentinel(
                        handle,
                        "__cruft_filehandle_webstream_controller",
                        controller.clone(),
                    );
                }

                let has_bytes = matches!(&chunk, Value::Object(bid)
                    if matches!(rt.object_get(*bid, "length"), Value::Number(n) if n > 0.0));
                if has_bytes {
                    let enqueue = rt.object_get(*cid, "enqueue");
                    rt.call_function(enqueue, controller.clone(), vec![chunk])?;
                }
                let close = rt.object_get(*cid, "close");
                rt.call_function(close, controller, Vec::new())?;
            }
            if matches!(rt.object_get(this, "__auto_close"), Value::Boolean(true)) {
                let handle = rt.object_get(this, "__filehandle");
                if let Value::Object(handle) = handle {
                    let close = rt.object_get(handle, "close");
                    if rt.is_callable(&close) {
                        let _ = rt.call_function(close, Value::Object(handle), Vec::new());
                    }
                }
            }
            Ok(Value::Undefined)
        });

        rt.materialize_lazy_global("ReadableStream");
        let rs_ctor = rt.global_get_binding("ReadableStream");
        let stream = rt.construct(rs_ctor, vec![Value::Object(source)])?;
        rt.set_engine_sentinel(
            handle,
            "__cruft_filehandle_webstream_active",
            Value::Boolean(true),
        );
        Ok(stream)
    });
}

fn normalize_filehandle_fd_arg(rt: &Runtime, args: &mut [Value]) {
    let Some(first) = args.first_mut() else {
        return;
    };
    let Value::Object(id) = first else {
        return;
    };

    let fd = match rt.object_get(*id, "__cruft_fd") {
        Value::Number(fd) => fd,
        _ => return,
    };
    *first = Value::Number(fd);
}

fn required_numeric_fd(
    rt: &mut Runtime,
    args: &[Value],
    operation: &str,
) -> Result<i32, RuntimeError> {
    if let Some(Value::Number(fd)) = args.first() {
        if !fd.is_finite() || fd.fract() != 0.0 {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "RangeError",
                "ERR_OUT_OF_RANGE",
                &format!(
                    "The value of \"fd\" is out of range. It must be an integer. Received {}",
                    read_number_display(*fd)
                ),
            ));
        }
        if *fd < 0.0 || *fd > i32::MAX as f64 {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "RangeError",
                "ERR_OUT_OF_RANGE",
                &format!(
                    "The value of \"fd\" is out of range. It must be >= 0 && <= {}. Received {}",
                    i32::MAX,
                    read_number_display(*fd)
                ),
            ));
        }
        return Ok(*fd as i32);
    }
    let received = match args.first() {
        Some(Value::String(_)) => "type string",
        Some(Value::Boolean(_)) => "type boolean",
        Some(Value::Undefined) | None => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Object(_)) => "an instance of Object",
        Some(Value::Symbol(_)) => "type symbol",
        _ => "an invalid value",
    };
    let message = format!("The \"fd\" argument must be of type number. Received {received}");
    if let Some(error) = rusty_js_runtime::intrinsics::make_error_instance(
        rt,
        "TypeError",
        &format!("ERR_INVALID_ARG_TYPE: {message}"),
    ) {
        rt.object_set(
            error,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "ERR_INVALID_ARG_TYPE".to_string(),
            ))),
        );
        return Err(RuntimeError::Thrown(Value::Object(error)));
    }
    Err(RuntimeError::TypeError(format!(
        "{operation}: ERR_INVALID_ARG_TYPE: {message}"
    )))
}

fn read_number_display(value: f64) -> String {
    rusty_js_runtime::node_received::out_of_range_number(value)
}

fn required_read_index(
    rt: &mut Runtime,
    value: Option<&Value>,
    key: &str,
    max: usize,
) -> Result<usize, RuntimeError> {

    let value = match value {
        Some(Value::Number(value)) => *value,
        Some(Value::String(value)) => value.as_str().parse::<f64>().map_err(|_| {
            crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"{key}\" argument must be of type number"),
            )
        })?,
        _ => {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"{key}\" argument must be of type number"),
            ));
        }
    };
    if !value.is_finite() || value.fract() != 0.0 {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "RangeError",
            "ERR_OUT_OF_RANGE",
            &format!(
                "The value of \"{key}\" is out of range. It must be an integer. Received {}",
                read_number_display(value)
            ),
        ));
    }
    if value < 0.0 {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "RangeError",
            "ERR_OUT_OF_RANGE",
            &format!(
                "The value of \"{key}\" is out of range. It must be >= 0. Received {}",
                read_number_display(value)
            ),
        ));
    }
    if value > max as f64 {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "RangeError",
            "ERR_OUT_OF_RANGE",
            &format!(
                "The value of \"{key}\" is out of range. It must be <= {max}. Received {}",
                read_number_display(value)
            ),
        ));
    }
    Ok(value as usize)
}

fn required_read_position(
    rt: &mut Runtime,
    value: &Value,
    length: usize,
) -> Result<Option<u64>, RuntimeError> {
    if matches!(value, Value::Undefined | Value::Null) {
        return Ok(None);
    }
    let max = (i64::MAX as u64).saturating_sub(length as u64);
    let parsed = match value {
        Value::Number(n) => {
            if !n.is_finite() || n.fract() != 0.0 || *n < -1.0 || *n > 9_007_199_254_740_991.0 {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "RangeError",
                    "ERR_OUT_OF_RANGE",
                    "The value of \"position\" is out of range",
                ));
            }
            *n as i128
        }
        Value::BigInt(n) => n.to_decimal().parse::<i128>().unwrap_or(i128::MAX),
        _ => {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"position\" argument must be of type number or bigint",
            ))
        }
    };
    if parsed == -1 {
        return Ok(None);
    }
    if parsed < 0 || parsed > max as i128 {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "RangeError",
            "ERR_OUT_OF_RANGE",
            "The value of \"position\" is out of range",
        ));
    }
    Ok(Some(parsed as u64))
}

fn required_read_call(
    rt: &mut Runtime,
    args: &[Value],
    operation: &str,
) -> Result<(i32, ObjectRef, usize, usize, Option<u64>), RuntimeError> {
    let fd = required_numeric_fd(rt, args, operation)?;
    let options_first = matches!(args.get(1), Some(Value::Object(id))
        if args.len() == 2 && rt.typed_array_view_bytes(*id).is_none());
    let options = match args.get(1) {

        Some(Value::Object(id)) if args.len() == 2 && rt.typed_array_view_bytes(*id).is_none() => {
            Some(*id)
        }
        _ => match args.get(2) {
            Some(Value::Object(id)) if args.len() == 3 => {
                let value = Value::Object(*id);
                let is_array = matches!(
                    rt.array_is_array_via(&[value.clone()])?,
                    Value::Boolean(true)
                );
                if is_array || rt.is_callable(&value) {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"options\" argument must be of type object",
                    ));
                }
                Some(*id)
            }
            Some(Value::Null) | Some(Value::Undefined) if args.len() == 3 => None,
            Some(_) if args.len() == 3 => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"options\" argument must be of type object",
                ))
            }
            _ => None,
        },
    };
    let buffer_value = match options {
        Some(id) if options_first => read_stream_option(rt, id, "buffer")?,
        _ => args.get(1).cloned().unwrap_or(Value::Undefined),
    };
    let buffer = match buffer_value {
        Value::Object(id) if rt.typed_array_view_bytes(id).is_some() => id,
        Value::Number(value) => return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            &format!("The \"buffer\" argument must be an instance of Buffer, TypedArray, or DataView. Received type number ({})", read_number_display(value)),
        )),
        _ => {
            let detail = if options.is_some() {
                "The \"buffer\" argument must be an instance of Buffer, TypedArray, or DataView. Received an instance of Object"
            } else {
                "The \"buffer\" argument must be an instance of Buffer, TypedArray, or DataView"
            };
            return Err(crate::node_stubs::node_code_error(rt, "TypeError", "ERR_INVALID_ARG_TYPE", detail));
        }
    };
    let buffer_len = rt
        .typed_array_view_bytes(buffer)
        .map(|bytes| bytes.len())
        .unwrap_or(0);

    let offset_value = match options {
        Some(id) => read_stream_option(rt, id, "offset")?,
        None if args.len() == 3 => Value::Undefined,
        None => args.get(2).cloned().unwrap_or(Value::Undefined),
    };
    let offset = if matches!(offset_value, Value::Undefined | Value::Null) {
        0
    } else {
        required_read_index(rt, Some(&offset_value), "offset", buffer_len)?
    };
    let length_value = match options {
        Some(id) => read_stream_option(rt, id, "length")?,
        None if args.len() == 3 => Value::Undefined,
        None => args.get(3).cloned().unwrap_or(Value::Undefined),
    };
    if buffer_len == 0
        && matches!(&length_value, Value::Number(length) if length.is_finite() && *length > 0.0)
    {
        let kind = match rt.object_get(buffer, "__ta_kind") {
            Value::String(kind) => kind.as_str().to_string(),
            _ => "Uint8Array".to_string(),
        };
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_VALUE",
            &format!("The argument 'buffer' is empty and cannot be written. Received {kind}(0) []"),
        ));
    }
    let length = if matches!(length_value, Value::Undefined | Value::Null) {
        buffer_len.saturating_sub(offset)
    } else {
        required_read_index(
            rt,
            Some(&length_value),
            "length",
            buffer_len.saturating_sub(offset),
        )?
    };
    let position_value = match options {
        Some(id) => read_stream_option(rt, id, "position")?,
        None if args.len() == 3 => Value::Undefined,
        None => args.get(4).cloned().unwrap_or(Value::Undefined),
    };
    let position = required_read_position(rt, &position_value, length)?;
    Ok((fd, buffer, offset, length, position))
}

fn required_write_call(
    rt: &mut Runtime,
    args: &[Value],
    operation: &str,
) -> Result<(i32, Vec<u8>, Option<u64>), RuntimeError> {
    let fd = required_numeric_fd(rt, args, operation)?;
    let value = args.get(1).cloned().unwrap_or(Value::Undefined);
    let Value::Object(buffer) = value else {

        let encoding = match args.get(3) {
            None | Some(Value::Undefined | Value::Null) => None,
            Some(Value::String(encoding)) => Some(encoding.as_str()),
            Some(_) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"encoding\" argument must be of type string",
                ))
            }
        };
        if let (Some(encoding), Value::String(text)) = (encoding, &value) {
            if encoding.eq_ignore_ascii_case("hex") && text.len() % 2 != 0 {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_VALUE",
                    &format!(
                        "The 'encoding' is invalid for data of length {}",
                        text.len()
                    ),
                ));
            }
        }
        let data = required_fs_write_data_bytes(rt, args.get(1), encoding, "buffer", operation)?;
        let position =
            required_read_position(rt, args.get(2).unwrap_or(&Value::Undefined), data.len())?;
        return Ok((fd, data, position));
    };
    let Some(view) = rt.typed_array_view_bytes(buffer) else {
        let _ = required_fs_write_data_bytes(rt, args.get(1), None, "buffer", operation)?;
        unreachable!("validated binary write carrier has a byte view")
    };
    let buffer_len = view.len();
    let options = match args.get(2) {
        Some(Value::Object(id)) => {
            let option_value = Value::Object(*id);
            let is_array = matches!(
                rt.array_is_array_via(&[option_value.clone()])?,
                Value::Boolean(true)
            );
            if is_array || rt.is_callable(&option_value) {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"options\" argument must be of type object",
                ));
            }
            Some(*id)
        }
        Some(Value::Null | Value::Undefined) | None => None,

        Some(Value::Number(_)) if args.len() == 3 => None,
        Some(_) if args.len() == 3 => {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"options\" argument must be of type object",
            ))
        }
        _ => None,
    };
    let offset_value = match options {
        Some(id) => read_stream_option(rt, id, "offset")?,
        None => args.get(2).cloned().unwrap_or(Value::Undefined),
    };
    let offset = if matches!(offset_value, Value::Undefined | Value::Null) {
        0
    } else {
        required_read_index(rt, Some(&offset_value), "offset", buffer_len)?
    };
    let length_value = match options {
        Some(id) => read_stream_option(rt, id, "length")?,
        None => args.get(3).cloned().unwrap_or(Value::Undefined),
    };
    let length = if matches!(length_value, Value::Undefined | Value::Null) {
        buffer_len.saturating_sub(offset)
    } else {
        required_read_index(
            rt,
            Some(&length_value),
            "length",
            buffer_len.saturating_sub(offset),
        )?
    };
    let position_value = match options {
        Some(id) => read_stream_option(rt, id, "position")?,
        None => args.get(4).cloned().unwrap_or(Value::Undefined),
    };
    let position = required_read_position(rt, &position_value, length)?;
    Ok((fd, view[offset..offset + length].to_vec(), position))
}

fn required_readv_call(
    rt: &mut Runtime,
    args: &[Value],
    operation: &str,
) -> Result<(i32, Vec<(ObjectRef, usize)>, Option<u64>), RuntimeError> {
    let fd = required_numeric_fd(rt, args, operation)?;
    let buffers = match args.get(1) {
        Some(Value::Object(id))
            if matches!(
                rt.array_is_array_via(&[Value::Object(*id)])?,
                Value::Boolean(true)
            ) =>
        {
            *id
        }
        _ => {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"buffers\" argument must be an ArrayBufferView[]",
            ))
        }
    };
    let length = match read_stream_option(rt, buffers, "length")? {
        Value::Number(length) if length.is_finite() && length >= 0.0 && length.fract() == 0.0 => {
            length as usize
        }
        _ => {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"buffers\" argument must be an ArrayBufferView[]",
            ))
        }
    };
    let mut targets = Vec::with_capacity(length);
    let mut total_length = 0usize;
    for index in 0..length {
        let value = read_stream_option(rt, buffers, &index.to_string())?;
        let Value::Object(buffer) = value else {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"buffers\" argument must be an ArrayBufferView[]",
            ));
        };
        let Some(bytes) = rt.typed_array_view_bytes(buffer) else {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"buffers\" argument must be an ArrayBufferView[]",
            ));
        };
        total_length = total_length.saturating_add(bytes.len());
        targets.push((buffer, bytes.len()));
    }
    let position =
        required_read_position(rt, args.get(2).unwrap_or(&Value::Undefined), total_length)?;
    Ok((fd, targets, position))
}

fn attach_vector_io_promisify(rt: &mut Runtime, fs: ObjectRef, name: &str, count_key: &str) {
    let Value::Object(original) = rt.object_get(fs, name) else {
        return;
    };
    let count_key = count_key.to_string();
    let custom = make_callable_rooted(
        rt,
        "vectorIoPromisified",
        vec![original],
        move |rt, args| {
            let promise = new_promise(rt);
            let cb = make_callable_rooted(rt, "vectorIoPromisifyCallback", vec![promise], {
                let count_key = count_key.clone();
                move |rt, cb_args| {
                    let err = cb_args.first().cloned().unwrap_or(Value::Null);
                    if !matches!(err, Value::Null | Value::Undefined | Value::Boolean(false)) {
                        reject_promise(rt, promise, err);
                        return Ok(Value::Undefined);
                    }
                    let result = new_object(rt);
                    rt.object_set(
                        result,
                        count_key.clone().into(),
                        cb_args.get(1).cloned().unwrap_or(Value::Undefined),
                    );
                    rt.object_set(
                        result,
                        "buffers".into(),
                        cb_args.get(2).cloned().unwrap_or(Value::Undefined),
                    );
                    resolve_promise(rt, promise, Value::Object(result));
                    Ok(Value::Undefined)
                }
            });
            let mut call_args = args.to_vec();
            call_args.push(Value::Object(cb));
            match rt.call_function(Value::Object(original), Value::Undefined, call_args) {
                Ok(_) => {}
                Err(err) => {
                    let error = fs_error_from_runtime(rt, err);
                    reject_promise(rt, promise, error);
                }
            }
            Ok(Value::Object(promise))
        },
    );
    rt.object_set(
        original,
        "@@sym:nodejs.util.promisify.custom".into(),
        Value::Object(custom),
    );
}

fn attach_scalar_io_promisify(rt: &mut Runtime, fs: ObjectRef, name: &str, count_key: &str) {
    let Value::Object(original) = rt.object_get(fs, name) else {
        return;
    };
    let count_key = count_key.to_string();
    let custom = make_callable_rooted(
        rt,
        "scalarIoPromisified",
        vec![original],
        move |rt, args| {
            let promise = new_promise(rt);
            let cb = make_callable_rooted(rt, "scalarIoPromisifyCallback", vec![promise], {
                let count_key = count_key.clone();
                move |rt, cb_args| {
                    let err = cb_args.first().cloned().unwrap_or(Value::Null);
                    if !matches!(err, Value::Null | Value::Undefined | Value::Boolean(false)) {
                        reject_promise(rt, promise, err);
                        return Ok(Value::Undefined);
                    }
                    let result = new_object(rt);
                    rt.object_set(
                        result,
                        count_key.clone().into(),
                        cb_args.get(1).cloned().unwrap_or(Value::Undefined),
                    );
                    rt.object_set(
                        result,
                        "buffer".into(),
                        cb_args.get(2).cloned().unwrap_or(Value::Undefined),
                    );
                    resolve_promise(rt, promise, Value::Object(result));
                    Ok(Value::Undefined)
                }
            });
            let mut call_args = args.to_vec();
            call_args.push(Value::Object(cb));
            if let Err(err) = rt.call_function(Value::Object(original), Value::Undefined, call_args)
            {
                let error = fs_error_from_runtime(rt, err);
                reject_promise(rt, promise, error);
            }
            Ok(Value::Object(promise))
        },
    );
    rt.object_set(
        original,
        "@@sym:nodejs.util.promisify.custom".into(),
        Value::Object(custom),
    );
}

fn attach_exists_promisify(rt: &mut Runtime, fs: ObjectRef) {
    let Value::Object(original) = rt.object_get(fs, "exists") else {
        return;
    };
    let custom = make_callable_rooted(rt, "existsPromisified", vec![original], move |rt, args| {
        let promise = new_promise(rt);
        let cb = make_callable_rooted(
            rt,
            "existsPromisifyCallback",
            vec![promise],
            move |rt, cb_args| {
                resolve_promise(
                    rt,
                    promise,
                    cb_args.first().cloned().unwrap_or(Value::Boolean(false)),
                );
                Ok(Value::Undefined)
            },
        );
        let mut call_args = args.to_vec();
        call_args.push(Value::Object(cb));
        if let Err(err) = rt.call_function(Value::Object(original), Value::Undefined, call_args) {
            let error = fs_error_from_runtime(rt, err);
            reject_promise(rt, promise, error);
        }
        Ok(Value::Object(promise))
    });
    rt.object_set(
        original,
        "@@sym:nodejs.util.promisify.custom".into(),
        Value::Object(custom),
    );
}

fn required_stat_path(
    rt: &mut Runtime,
    args: &[Value],
    operation: &str,
) -> Result<String, RuntimeError> {
    let valid = match args.first() {
        Some(Value::String(_)) => true,
        Some(Value::Object(id)) => {
            rt.obj(*id).is_buffer
                || matches!(rt.object_get(*id, "__url_href__"), Value::String(_))
                || matches!(rt.object_get(*id, "href"), Value::String(_))
        }
        _ => false,
    };
    if valid {
        return Ok(arg_path_or_url(rt, args, 0));
    }
    let message = "The \"path\" argument must be of type string or an instance of Buffer or URL";
    if let Some(error) = rusty_js_runtime::intrinsics::make_error_instance(
        rt,
        "TypeError",
        &format!("ERR_INVALID_ARG_TYPE: {message}"),
    ) {
        rt.object_set(
            error,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "ERR_INVALID_ARG_TYPE".to_string(),
            ))),
        );
        return Err(RuntimeError::Thrown(Value::Object(error)));
    }
    Err(RuntimeError::TypeError(format!(
        "{operation}: ERR_INVALID_ARG_TYPE: {message}"
    )))
}

fn required_truncate_len(rt: &mut Runtime, value: Option<&Value>) -> Result<u64, RuntimeError> {
    let Some(value) = value else {
        return Ok(0);
    };
    if matches!(value, Value::Undefined) {
        return Ok(0);
    }
    let Value::Number(len) = value else {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"len\" argument must be of type number",
        ));
    };
    if len.is_finite() && *len < 0.0 {
        return Ok(0);
    }
    if !len.is_finite() || len.fract() != 0.0 {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "RangeError",
            "ERR_OUT_OF_RANGE",
            &format!("The value of \"len\" is out of range. It must be an integer. Received {len}"),
        ));
    }
    Ok(*len as u64)
}

fn required_opendir_buffer_size(rt: &mut Runtime, args: &[Value]) -> Result<(), RuntimeError> {
    let Some(options) = args.get(1) else {
        return Ok(());
    };
    let Value::Object(options) = options else {
        if matches!(options, Value::Undefined) {
            return Ok(());
        }
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"options\" argument must be of type object",
        ));
    };
    let buffer_size = read_stream_option(rt, *options, "bufferSize")?;
    match buffer_size {
        Value::Undefined => Ok(()),
        Value::Number(value) if value.is_finite() && value.fract() == 0.0 && (1.0..=u32::MAX as f64).contains(&value) => Ok(()),
        Value::Number(value) if !value.is_finite() || value.fract() != 0.0 => Err(
            crate::node_stubs::node_code_error(
                rt,
                "RangeError",
                "ERR_OUT_OF_RANGE",
                &format!(
                    "The value of \"options.bufferSize\" is out of range. It must be an integer. Received {}",
                    read_number_display(value)
                ),
            ),
        ),
        Value::Number(value) => Err(crate::node_stubs::node_code_error(
            rt,
            "RangeError",
            "ERR_OUT_OF_RANGE",
            &format!(
                "The value of \"options.bufferSize\" is out of range. It must be >= 1 && <= {}. Received {}",
                u32::MAX,
                read_number_display(value)
            ),
        )),
        Value::String(value) => Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            &format!(
                "The \"options.bufferSize\" property must be of type number. Received type string ('{}')",
                value.as_str()
            ),
        )),
        Value::Null => Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"options.bufferSize\" property must be of type number. Received null",
        )),
        _ => Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"options.bufferSize\" property must be of type number",
        )),
    }
}

fn fs_rejection_value(error: RuntimeError) -> Value {
    match error {
        RuntimeError::Thrown(value) => value,
        RuntimeError::TypeError(message)
        | RuntimeError::RangeError(message)
        | RuntimeError::ReferenceError(message) => {
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message)))
        }
        other => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(format!(
            "{other:?}"
        )))),
    }
}

fn required_access_mode(rt: &mut Runtime, args: &[Value]) -> Result<u32, RuntimeError> {
    let Some(value) = args.get(1) else {
        return Ok(0);
    };
    let (code, message) = match value {
        Value::Number(mode)
            if mode.is_finite() && mode.fract() == 0.0 && (0.0..=7.0).contains(mode) =>
        {
            return Ok(*mode as u32);
        }
        Value::Number(_) => (
            "ERR_OUT_OF_RANGE",
            "The \"mode\" argument must be >= 0 and <= 7. Received an out of range value",
        ),
        _ => (
            "ERR_INVALID_ARG_TYPE",
            "The \"mode\" argument must be of type number",
        ),
    };
    let error = rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", message)
        .map(|id| {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(code))),
            );
            Value::Object(id)
        })
        .unwrap_or_else(|| {
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message)))
        });
    Err(RuntimeError::Thrown(error))
}

fn required_fs_mode(
    rt: &mut Runtime,
    value: Option<&Value>,
    operation: &str,
) -> Result<u32, RuntimeError> {
    let parsed = match value {
        Some(Value::Number(mode)) => {
            if !mode.is_finite() || mode.fract() != 0.0 {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "RangeError",
                    "ERR_OUT_OF_RANGE",
                    &format!(
                        "The value of \"mode\" is out of range. It must be an integer. Received {}",
                        read_number_display(*mode)
                    ),
                ));
            }
            if *mode < 0.0 || *mode > u32::MAX as f64 {
                return Err(crate::node_stubs::node_code_error(rt, "RangeError", "ERR_OUT_OF_RANGE", &format!("The value of \"mode\" is out of range. It must be >= 0 && <= {}. Received {}", u32::MAX, read_number_display(*mode))));
            }
            Some(*mode as u32)
        }
        Some(Value::String(mode)) => match u32::from_str_radix(mode.as_str(), 8) {
            Ok(mode) => Some(mode),
            Err(_) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_VALUE",
                    "The argument 'mode' must be a 32-bit unsigned integer or an octal string",
                ))
            }
        },
        None => Some(0o666),
        _ => None,
    };
    if let Some(mode) = parsed {
        return Ok(mode & 0o7777);
    }
    let message = "The \"mode\" argument must be of type number or string";
    let error = rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", message)
        .map(|id| {
            rt.object_set(
                id,
                "code".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "ERR_INVALID_ARG_TYPE",
                ))),
            );
            Value::Object(id)
        })
        .unwrap_or_else(|| {
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message)))
        });
    let _ = operation;
    Err(RuntimeError::Thrown(error))
}

fn required_open_flags(rt: &mut Runtime, value: Option<&Value>) -> Result<(), RuntimeError> {
    match value {
        None => Ok(()),
        Some(Value::Number(flag))
            if flag.is_finite()
                && flag.fract() == 0.0
                && *flag >= i32::MIN as f64
                && *flag <= i32::MAX as f64 =>
        {
            Ok(())
        }
        Some(Value::Number(_)) => Err(crate::node_stubs::node_code_error(
            rt,
            "RangeError",
            "ERR_OUT_OF_RANGE",
            "The value of \"flags\" is out of range. It must be a 32-bit signed integer",
        )),
        Some(Value::String(flag))
            if matches!(
                flag.as_str(),
                "r" | "r+"
                    | "rs"
                    | "sr"
                    | "rs+"
                    | "sr+"
                    | "w"
                    | "w+"
                    | "wx"
                    | "xw"
                    | "wx+"
                    | "xw+"
                    | "a"
                    | "a+"
                    | "ax"
                    | "xa"
                    | "ax+"
                    | "xa+"
                    | "as"
                    | "sa"
                    | "as+"
                    | "sa+"
            ) =>
        {
            Ok(())
        }
        _ => Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_VALUE",
            "The argument 'flags' is invalid",
        )),
    }
}

fn required_open_mode(rt: &mut Runtime, value: Option<&Value>) -> Result<u32, RuntimeError> {
    match value {
        None | Some(Value::Null) | Some(Value::Undefined) => Ok(0o666),
        value => required_fs_mode(rt, value, "open"),
    }
}

fn call_node_callback(
    rt: &mut Runtime,
    callback: Option<Value>,
    args: Vec<Value>,
    roots_key: Option<&str>,
) -> Result<(), RuntimeError> {
    if let Some(cb) = callback {
        crate::host_callback::deliver_user_callback(rt, cb, Value::Undefined, args, roots_key)?;
    }
    Ok(())
}

fn dispatch_async_result(rt: &mut Runtime, args: &[Value], result: Result<Value, Value>) -> Value {
    if let Some(cb) = trailing_callback(rt, args) {
        let cb_args = match result {
            Ok(v) => vec![Value::Null, v],
            Err(e) => vec![e],
        };
        let roots = crate::timer::roots_for_callback(&cb, &cb_args);
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "fs async callback",
            roots,
            move |rt| {
                crate::host_callback::deliver_user_callback(
                    rt,
                    cb,
                    Value::Undefined,
                    cb_args,
                    None,
                )?;
                Ok(())
            },
        );
        Value::Undefined
    } else {
        let p = new_promise(rt);
        match result {
            Ok(v) => resolve_promise(rt, p, v),
            Err(e) => reject_promise(rt, p, e),
        }
        Value::Object(p)
    }
}

fn dispatch_abortable_stat_result(
    rt: &mut Runtime,
    args: &[Value],
    result: Result<Value, Value>,
    signal: Option<ObjectRef>,
) -> Value {
    let aborted = move |rt: &mut Runtime| {
        signal.and_then(|signal| {
            matches!(rt.object_get(signal, "aborted"), Value::Boolean(true))
                .then(|| fs_abort_error(rt, rt.object_get(signal, "reason")))
        })
    };
    if let Some(cb) = trailing_callback(rt, args) {
        let mut roots = crate::timer::roots_for_callback(&cb, &[]);
        if let Some(signal) = signal {
            roots.push(signal);
        }
        if let Ok(Value::Object(value)) | Err(Value::Object(value)) = &result {
            roots.push(*value);
        }
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "fs stat async callback",
            roots,
            move |rt| {
                let args = match aborted(rt) {
                    Some(error) => vec![error],
                    None => match result {
                        Ok(value) => vec![Value::Null, value],
                        Err(error) => vec![error],
                    },
                };
                crate::host_callback::deliver_user_callback(rt, cb, Value::Undefined, args, None)?;
                Ok(())
            },
        );
        return Value::Undefined;
    }
    let promise = new_promise(rt);
    let mut roots = vec![promise];
    if let Some(signal) = signal {
        roots.push(signal);
    }
    if let Ok(Value::Object(value)) | Err(Value::Object(value)) = &result {
        roots.push(*value);
    }
    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "fs stat promise completion",
        roots,
        move |rt| {
            match aborted(rt) {
                Some(error) => reject_promise(rt, promise, error),
                None => match result {
                    Ok(value) => resolve_promise(rt, promise, value),
                    Err(error) => reject_promise(rt, promise, error),
                },
            }
            Ok(())
        },
    );
    Value::Object(promise)
}

fn fs_error_from_runtime(rt: &mut Runtime, e: RuntimeError) -> Value {
    let _ = rt;
    match e {
        RuntimeError::Thrown(v) => v,
        RuntimeError::TypeError(m)
        | RuntimeError::RangeError(m)
        | RuntimeError::ReferenceError(m) => {
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(m)))
        }
        other => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(format!(
            "{:?}",
            other
        )))),
    }
}

fn fs_annotate_async_rejection_stack(rt: &mut Runtime, error: Value, method: &str) -> Value {
    let Value::Object(id) = error.clone() else {
        return error;
    };
    if let Some(stack) = rt.obj(id).get_own("stack") {

        if stack.getter.is_none() && stack.setter.is_none() {
            return error;
        }
    }
    let Some(stack) = rt
        .obj(id)
        .get_own("__error_stack__")
        .and_then(|desc| match &desc.value {
            Value::String(stack) => Some(stack.as_str().to_string()),
            _ => None,
        })
    else {
        return error;
    };
    let frame = format!("    at async Object.{method} (node:internal/fs/promises)");
    if stack.lines().any(|line| line.trim() == frame.trim()) {
        return error;
    }
    let projected = match stack.split_once('\n') {
        Some((head, tail)) => format!("{head}\n{frame}\n{tail}"),
        None => format!("{stack}\n{frame}"),
    };
    rt.obj_mut(id).set_own_internal(
        "__error_stack__".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(projected))),
    );
    error
}

fn poll_fire_watchers(rt: &mut Runtime) -> bool {
    let now = std::time::Instant::now();
    let agent_id = rt.agent_id();

    let (due, stat_due): (
        Vec<(String, String, ObjectRef, Option<Value>, Option<String>)>,
        Vec<(String, Vec<Value>, ObjectRef, bool, bool)>,
    ) = WATCHERS.with(|w| {
        let mut w = w.borrow_mut();
        let mut out = Vec::new();
        let mut stat_out = Vec::new();
        for e in w.iter_mut() {
            if e.agent_id != agent_id {
                continue;
            }
            if let Some(events) = e.native_events.as_ref() {
                while let Ok(event) = events.try_recv() {
                    out.push((
                        event.event,
                        event.filename,
                        e.watcher_obj,
                        e.ignore.clone(),
                        e.filename_encoding.clone(),
                    ));
                }
                continue;
            }
            if now.duration_since(e.last_polled).as_millis() as u64 >= e.interval_ms {
                if e.stat_watcher {
                    let previously_present = e.last_mtime.is_some();
                    let (mtime, size) = mtime_size(&e.path);
                    let currently_present = mtime.is_some();
                    let changed = e.stat_initial_pending
                        || currently_present != previously_present
                        || (currently_present && (mtime != e.last_mtime || size != e.last_size));
                    e.last_mtime = mtime;
                    e.last_size = size;
                    e.last_polled = now;
                    e.stat_initial_pending = false;
                    if changed {
                        stat_out.push((
                            e.path.clone(),
                            e.listeners.clone(),
                            e.watcher_obj,
                            previously_present,
                            e.stat_bigint,
                        ));
                    }
                    continue;
                }
                let current = watch_snapshot(&e.path, e.recursive);
                let mut changes = Vec::new();
                for (filename, fingerprint) in &current {
                    match e.snapshot.get(filename) {
                        None => changes.push(("rename", filename.clone())),
                        Some(previous) if previous != fingerprint => {
                            changes.push(("change", filename.clone()))
                        }
                        _ => {}
                    }
                }
                for filename in e.snapshot.keys() {
                    if !current.contains_key(filename) {
                        changes.push(("rename", filename.clone()));
                    }
                }
                e.snapshot = current;
                let (mt, sz) = mtime_size(&e.path);
                e.last_mtime = mt;
                e.last_size = sz;
                for (event, filename) in changes {
                    out.push((
                        event.to_string(),
                        filename,
                        e.watcher_obj,
                        e.ignore.clone(),
                        e.filename_encoding.clone(),
                    ));
                }
                e.last_polled = now;
            }
        }
        (out, stat_out)
    });
    if due.is_empty() && stat_due.is_empty() {
        return false;
    }
    for (event, filename, watcher, ignore, filename_encoding) in due {
        if ignore
            .as_ref()
            .is_some_and(|ignore| watch_is_ignored(rt, ignore, &filename))
        {
            continue;
        }

        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "fs.watch listener",
            vec![watcher],
            move |rt| {
                if matches!(
                    rt.object_get(watcher, "__cruft_watcher_closed"),
                    Value::Boolean(true)
                ) {
                    return Ok(());
                }
                let filename = watch_filename_value(rt, &filename, filename_encoding.as_deref());
                fs_emit(
                    rt,
                    watcher,
                    "change",
                    vec![
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(event))),
                        filename,
                    ],
                );
                Ok(())
            },
        );
    }
    for (path, listeners, watcher, previously_present, bigint) in stat_due {
        let mut roots = vec![watcher];
        roots.extend(listeners.iter().cloned().filter_map(|value| match value {
            Value::Object(id) => Some(id),
            _ => None,
        }));
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "fs.watchFile listener",
            roots,
            move |rt| {
                let current = match std::fs::metadata(&path) {
                    Ok(metadata) => stat_object_opt(rt, &metadata, bigint),
                    Err(_) if bigint => zero_bigint_stat_object(rt),
                    Err(_) => zero_stat_object(rt),
                };

                let previous = if previously_present {
                    match std::fs::metadata(&path) {
                        Ok(metadata) => stat_object_opt(rt, &metadata, bigint),
                        Err(_) if bigint => zero_bigint_stat_object(rt),
                        Err(_) => zero_stat_object(rt),
                    }
                } else {
                    if bigint {
                        zero_bigint_stat_object(rt)
                    } else {
                        zero_stat_object(rt)
                    }
                };
                for listener in listeners {
                    if rt.is_callable(&listener) {
                        let _ = rt.call_function(
                            listener,
                            Value::Undefined,
                            vec![Value::Object(current), Value::Object(previous)],
                        );
                    }
                }
                Ok(())
            },
        );
    }
    true
}

fn watch_filename_value(rt: &mut Runtime, filename: &str, encoding: Option<&str>) -> Value {
    match encoding.map(|value| value.to_ascii_lowercase()) {
        Some(value) if value == "buffer" => {
            crate::node_stubs::intrinsic_buffer_from_bytes(rt, filename.as_bytes())
        }
        Some(value) if value == "hex" => {
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                filename
                    .as_bytes()
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>(),
            )))
        }
        _ => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(filename))),
    }
}

fn has_watchers(rt: &Runtime) -> bool {
    let agent_id = rt.agent_id();
    WATCHERS.with(|w| {
        w.borrow()
            .iter()
            .any(|entry| entry.agent_id == agent_id && entry.refed)
    })
}

pub fn active_handle_objects(rt: &Runtime) -> Vec<ObjectRef> {
    let agent_id = rt.agent_id();
    WATCHERS.with(|watchers| {
        watchers
            .borrow()
            .iter()
            .filter(|entry| entry.agent_id == agent_id)
            .map(|entry| entry.watcher_obj)
            .collect()
    })
}

pub fn active_request_objects(rt: &Runtime) -> Vec<ObjectRef> {
    let agent_id = rt.agent_id();
    ACTIVE_CALLBACK_REQUESTS.with(|requests| {
        requests
            .borrow()
            .iter()
            .filter_map(|(owner, request)| (*owner == agent_id).then_some(*request))
            .collect()
    })
}

#[allow(dead_code)]
fn sleep_until_next_poll() {
    let now = std::time::Instant::now();
    let next = WATCHERS.with(|w| {
        let w = w.borrow();
        let mut min_wait_ms: u64 = 1000;
        for e in w.iter() {
            let elapsed = now.duration_since(e.last_polled).as_millis() as u64;
            let remaining = e.interval_ms.saturating_sub(elapsed);
            if remaining < min_wait_ms {
                min_wait_ms = remaining;
            }
        }
        min_wait_ms.max(10)
    });
    std::thread::sleep(std::time::Duration::from_millis(next));
}

fn next_idle_event_wait(rt: &Runtime) -> std::time::Duration {
    let now = std::time::Instant::now();
    let agent_id = rt.agent_id();
    let watcher_ms = WATCHERS.with(|w| {
        w.borrow()
            .iter()
            .filter(|entry| entry.agent_id == agent_id && entry.refed)
            .map(|entry| {
                entry
                    .interval_ms
                    .saturating_sub(now.duration_since(entry.last_polled).as_millis() as u64)
            })
            .min()
            .unwrap_or(u64::MAX)
    });
    let timer_ms = crate::timer::next_due_ms(rt).unwrap_or(u64::MAX);
    std::time::Duration::from_millis(watcher_ms.min(timer_ms).min(1000).max(1))
}

pub(crate) fn poll_due_timers(rt: &mut Runtime) -> Result<bool, RuntimeError> {

    crate::node_stubs::node_timing_count_loop_iteration(rt);
    crate::node_stubs::perf_event_loop_delay_iteration(rt);
    crate::node_stubs::perf_publish_completed_collections(rt);

    let has_other_referenced_work = crate::timer::has_pending(rt)
        || has_watchers(rt)
        || rusty_js_runtime::napi::has_pending(rt)
        || crate::net::has_refed_handles(rt)
        || crate::ipc::has_open(rt)
        || crate::http::has_refed_handles(rt)
        || crate::http::has_pending_client(rt)
        || crate::tls::has_refed_handles(rt)
        || crate::ws::has_active_sessions_for_runtime(rt)
        || crate::stdin::has_pending(rt)
        || crate::dns::has_pending_resolver_queries(rt)
        || crate::dgram::has_refed_handles(rt);
    let due_timers =
        crate::timer::drain_due_pairs_for_runtime_with_liveness(rt, has_other_referenced_work);
    if due_timers.is_empty() {
        return Ok(false);
    }
    for (id, cb, args, repeat, async_context, async_resource, diagnostic_label) in due_timers {
        let continuation_policy = match &cb {
            Value::Object(callback) => rt.compartment_continuation_policy(*callback),
            _ => None,
        };
        let roots = crate::timer::roots_for_callback_with_resource(&cb, &args, async_resource);
        let phase = if diagnostic_label.is_some_and(|label| label.starts_with("Immediate.")) {
            HostEnqueuePhase::ImmediateCallbackMacrotask
        } else {
            HostEnqueuePhase::TimerCallbackMacrotask
        };
        rt.enqueue_host_phase_rooted_with_async_context_and_diagnostic_label(
            phase,
            "timer callback",
            roots,
            async_context,
            diagnostic_label,
            move |rt| {

                if let Value::Object(global) = rt.global_get("globalThis") {
                    rt.set_engine_sentinel(
                        global,
                        "__cruft_event_loop_turn_started",
                        Value::Boolean(true),
                    );
                }

                if let Value::Object(callback_id) = cb {
                    if rt.heap.get(callback_id).is_none()
                        || continuation_policy.is_some_and(|policy| {
                            rt.is_compartment_closed(policy.compartment_id)
                        })
                    {
                        crate::timer::finish_admitted_timer_job(rt, id);
                        return Ok(());
                    }
                }
                if matches!(async_resource, Some(resource) if matches!(rt.object_get(resource, "_destroyed"), Value::Boolean(true))) {
                    crate::timer::finish_admitted_timer_job(rt, id);
                    return Ok(());
                }
                if crate::timer::take_admitted_one_shot_cancellation(rt, id) {
                    crate::timer::finish_admitted_timer_job(rt, id);
                    return Ok(());
                }

                let domain = async_resource.and_then(|resource| match rt.object_get(resource, "__cruft_domain__") {
                    Value::Object(domain) => Some(domain),
                    _ => None,
                });
                let invoke = |rt: &mut Runtime| -> Result<(), RuntimeError> {
                if let Some(domain) = domain {
                    let run = rt.object_get(domain, "run");
                    let mut domain_args = Vec::with_capacity(args.len() + 1);
                    domain_args.push(cb);
                    domain_args.extend(args);
                    rt.call_function(run, Value::Object(domain), domain_args).map(|_| ())?;
                } else if let Some(resource) = async_resource {
                    crate::node_stubs::async_hooks_call_with_global_resource_and_microtasks(
                        rt,
                        resource,
                        cb,
                        Value::Object(resource),
                        args,
                    )
                    .map(|_| ())?;
                } else {
                    rt.call_function(cb, Value::Undefined, args).map(|_| ())?;
                }
                Ok(())
                };
                if let Some(policy) = continuation_policy {
                    let prior = rt.set_active_compartment_continuation_policy(Some(policy));
                    let continuation_result = rt.run_with_compartment_continuation(policy, invoke);
                    rt.set_active_compartment_continuation_policy(prior);
                    match continuation_result {
                        Ok(Ok(())) => {}
                        Ok(Err(RuntimeError::Interrupted))
                        | Ok(Err(RuntimeError::StepBudgetExceeded { .. }))
                        | Err(RuntimeError::Interrupted)
                        | Err(RuntimeError::StepBudgetExceeded { .. }) => {

                            if repeat {
                                crate::timer::expire_timer(rt, id);
                            }
                        }
                        Ok(Err(error)) | Err(error) => return Err(error),
                    }
                } else {
                    invoke(rt)?;
                }
                if repeat {
                    let rearmed = crate::timer::rearm_admitted_repeat(rt, id);
                    if let Some(resource) = async_resource {
                        if rearmed {
                            crate::timer::reconcile_repeat_handle(rt, id, resource);
                        }
                    }
                }
                if !repeat {
                    let promoted = crate::timer::promote_admitted_one_shot_repeat(rt, id);
                    if !promoted {
                        if let Some(resource) = async_resource {
                            crate::node_stubs::async_hooks_emit_destroy_for_global(
                                rt,
                                Value::Object(resource),
                            )?;
                        }
                    }
                    crate::timer::finish_admitted_one_shot(rt, id);
                }
                crate::timer::finish_admitted_timer_job(rt, id);
                Ok(())
            },
        );
        if !repeat {
            crate::timer::release_roots(rt, id);
        }
    }
    Ok(true)
}

fn idle_chain() -> Vec<Box<dyn crate::host_surfaces::HostSurface>> {
    use crate::host_surfaces::named;
    vec![

        named("process-signals", |rt, _| {
            Ok(crate::process::poll_signals(rt))
        }),

        named("napi-inbox", |rt, _| {
            Ok(rusty_js_runtime::napi::drain_main_inbox(rt) > 0)
        }),

        named("timers", |rt, _| poll_due_timers(rt)),

        named("http-client", |rt, _| crate::http::client_poll_io(rt)),

        named("fetch", |rt, _| crate::fetch::fetch_poll_io(rt)),

        named("crypto-async", |rt, _| crate::crypto::poll_async_crypto(rt)),

        named("spawn-harvest", |rt, _| crate::spawn::harvest(rt)),

        named("dgram", |rt, _| crate::dgram::poll_io(rt)),

        named("dns-resolver", |rt, _| crate::dns::poll_io(rt)),

        named("ipc", |rt, _| crate::ipc::harvest(rt)),

        named("http2-client", |rt, _| {
            crate::http2_client::client_poll_io(rt)
        }),
        named("http2-server", |rt, _| crate::http2_client::server_poll(rt)),

        named("net-harvest", |rt, _| crate::net::harvest_socket_io(rt)),

        named("ws", |rt, pass| {
            pass.had_ws_sessions = crate::ws::has_active_sessions_for_runtime(rt);
            crate::ws::poll_io(rt)
        }),

        named("http-server", |rt, _| crate::http::poll_io_nonsticky(rt)),

        named("net", |rt, _| crate::net::poll_io(rt)),

        named("tls", |rt, _| crate::tls::poll_io(rt)),

        named("spawn", |rt, _| crate::spawn::poll_io(rt)),

        named("ipc-liveness", |rt, _| crate::ipc::poll_io(rt)),

        named("http2-server-liveness", |rt, _| {
            Ok(crate::http2_client::server_liveness(rt))
        }),

        named("stdin", |rt, _| crate::stdin::poll_io(rt)),
    ]
}

pub fn process_promise_rejections(rt: &mut Runtime) -> Result<bool, RuntimeError> {

    if rt.has_pending_ticks_or_microtasks() {
        return Ok(false);
    }

    let handled_late = rt.drain_rejection_handled();
    if !handled_late.is_empty() {
        for id in handled_late {

            if !crate::process::has_process_listener(rt, "rejectionHandled") {
                crate::process::emit_rejection_handled_warning(rt, id);
                continue;
            }
            {

                crate::process::emit_process_event_checked(
                    rt,
                    "rejectionHandled",
                    vec![Value::Object(id)],
                )?;
            }
        }
        return Ok(true);
    }
    if crate::process::unhandled_rejections_strict(rt)
        && crate::process::has_process_listener(rt, "uncaughtException")
    {
        let mut unhandled = rt.drain_unhandled_rejections();
        if !unhandled.is_empty() {
            unhandled.sort_by_key(|(id, _)| id.0);
            crate::process::deliver_strict_unhandled_rejections(rt, &unhandled);
            return Ok(true);
        }
    } else if crate::process::unhandled_rejections_none(rt) {

        let mut unhandled = rt.drain_unhandled_rejections();
        if !unhandled.is_empty() {
            unhandled.sort_by_key(|(id, _)| id.0);
            for (id, reason) in &unhandled {
                if crate::process::has_process_listener(rt, "unhandledRejection") {
                    crate::process::emit_process_event_checked(
                        rt,
                        "unhandledRejection",
                        vec![reason.clone(), Value::Object(*id)],
                    )?;
                }
            }
            return Ok(true);
        }
    } else if crate::process::unhandled_rejections_warn(rt) {
        let mut unhandled = rt.drain_unhandled_rejections();
        if !unhandled.is_empty() {
            unhandled.sort_by_key(|(id, _)| id.0);
            crate::process::deliver_warn_unhandled_rejections(rt, &unhandled);
            return Ok(true);
        }
    } else if crate::process::unhandled_rejections_strict(rt) {

    } else if crate::process::has_process_listener(rt, "unhandledRejection") {
        let mut unhandled = rt.drain_unhandled_rejections();
        if !unhandled.is_empty() {

            unhandled.sort_by_key(|(id, _)| id.0);
            for (id, reason) in &unhandled {

                crate::process::emit_process_event(
                    rt,
                    "unhandledRejection",
                    vec![reason.clone(), Value::Object(*id)],
                );
            }
            return Ok(true);
        }
    } else if !crate::process::unhandled_rejections_warn(rt)
        && !crate::process::unhandled_rejections_strict(rt)
        && std::env::var("CRUFT_UNHANDLED_REJECTION").map_or(true, |p| p.is_empty())
        && crate::process::has_process_listener(rt, "uncaughtException")
    {

        let mut unhandled = rt.drain_unhandled_rejections();
        if !unhandled.is_empty() {
            unhandled.sort_by_key(|(id, _)| id.0);
            for (_id, reason) in &unhandled {
                let error = crate::process::unhandled_rejection_error(rt, reason);
                let origin = Value::String(std::rc::Rc::new(
                    rusty_js_runtime::value::JsString::from("unhandledRejection"),
                ));
                crate::process::emit_process_event_checked(
                    rt,
                    "uncaughtException",
                    vec![error, origin],
                )?;
            }
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn install_poll_io(rt: &mut Runtime) {
    rt.install_host_hook(HostHook::ProcessRejections(Box::new(
        process_promise_rejections,
    )));
    rt.install_host_hook(HostHook::PollIo(Box::new(|rt: &mut Runtime| {
        trace_poll_io("enter", "");

        crate::node_stubs::perf_event_loop_delay_poll(rt);

        if process_promise_rejections(rt)? {
            return Ok(true);
        }
        let entries = drain_pending();
        trace_poll_io("pending-drained", format!("entries={}", entries.len()));
        if entries.is_empty() {

            let mut pass = crate::host_surfaces::PollPass::default();

            let mut timer_progressed = false;
            for surface in idle_chain().iter_mut() {
                trace_poll_io(&format!("{}:begin", surface.name()), "");
                let progressed = surface.poll(rt, &mut pass)?;
                trace_poll_io(
                    &format!("{}:end", surface.name()),
                    if progressed { "progressed=true" } else { "progressed=false" },
                );
                if surface.name() == "timers" && progressed {
                    timer_progressed = true;
                    continue;
                }
                if progressed {
                    return Ok(true);
                }
            }
            if timer_progressed {
                return Ok(true);
            }

            if crate::http::has_pending_client(rt)
                || crate::http2_client::has_pending_client(rt)
                || crate::fetch::has_pending_fetch(rt)
                || crate::crypto::has_pending_async_crypto(rt)
            {
                if crate::http::client_poll_io(rt)?
                    || crate::fetch::fetch_poll_io(rt)?
                    || crate::crypto::poll_async_crypto(rt)?
                    || crate::http2_client::client_poll_io(rt)?
                {
                    return Ok(true);
                }
            }
            let has_w = has_watchers(rt);
            let has_t = crate::timer::has_pending(rt);
            let has_napi = rusty_js_runtime::napi::has_pending(rt);
            let has_ipc = crate::ipc::has_open_inprocess_workers(rt);
            let has_ws = crate::ws::has_active_sessions_for_runtime(rt);

            let has_net = crate::net::has_refed_handles(rt);

            let has_http = crate::http::has_refed_handles(rt);
            let has_tls = crate::tls::has_refed_handles(rt);

            let has_stdin = crate::stdin::has_pending(rt);
            let has_dns = crate::dns::has_pending_resolver_queries(rt);
            let has_dgram = crate::dgram::has_refed_handles(rt);
            if has_w {
                trace_poll_io("watchers:begin", "");
                if poll_fire_watchers(rt) {
                    trace_poll_io("watchers:end", "progressed=true");
                    return Ok(true);
                }
                trace_poll_io("watchers:end", "progressed=false");
            }
            if has_w || has_t || has_napi || has_ipc || has_ws || has_net || has_http || has_tls || has_stdin || has_dns || has_dgram {
                trace_poll_io(
                    "sleep:begin",
                    format!(
                        "has_w={has_w} has_t={has_t} has_napi={has_napi} has_ipc={has_ipc} has_ws={has_ws} has_net={has_net} has_http={has_http} has_tls={has_tls} has_stdin={has_stdin} has_dgram={has_dgram}"
                    ),
                );
                if rt.reactor_host_poll_active() {
                    rt.report_reactor_host_idle(next_idle_event_wait(rt));
                    trace_poll_io("sleep:end", "pending=true");
                    return Ok(false);
                } else if has_ws && !has_w && !has_t && !has_napi && !has_ipc && !has_net && !has_http && !has_stdin {

                    let started = std::time::Instant::now();
                    std::thread::sleep(std::time::Duration::from_micros(250));
                    crate::node_stubs::node_timing_record_idle_wait(rt, started.elapsed());
                } else if has_napi && !has_w && !has_t && !has_ipc && !has_net && !has_http && !has_stdin {

                    let observed = rt.agent_wake_generation();
                    let drained = rusty_js_runtime::napi::drain_main_inbox(rt);
                    if drained > 0 {
                        trace_poll_io("napi-inbox:post-sleep-race", format!("drained={drained}"));
                        return Ok(true);
                    }
                    let started = std::time::Instant::now();
                    let _ =
                        rt.wait_agent_wake_timeout(observed, std::time::Duration::from_secs(1));
                    crate::node_stubs::node_timing_record_idle_wait(rt, started.elapsed());
                } else {

                    let observed = rt.agent_wake_generation();
                    if has_http && crate::http::poll_io(rt)? {
                        trace_poll_io("http-readiness:post-sample", "progressed=true");
                        return Ok(true);
                    }
                    let started = std::time::Instant::now();
                    let _ = rt.wait_agent_wake_timeout(observed, next_idle_event_wait(rt));
                    crate::node_stubs::node_timing_record_idle_wait(rt, started.elapsed());
                }
                trace_poll_io("sleep:end", "progressed=true");
                return Ok(true);
            }
            if crate::http::has_pending_client(rt)
                || crate::http2_client::has_pending_client(rt)
                || crate::fetch::has_pending_fetch(rt)
                || crate::crypto::has_pending_async_crypto(rt)
            {
                trace_poll_io("pending-client-fetch-sleep:begin", "");
                let observed = rt.agent_wake_generation();
                if crate::http::client_poll_io(rt)? {
                    trace_poll_io("pending-client-fetch-sleep:end", "http-progressed=true");
                    return Ok(true);
                }
                if crate::fetch::fetch_poll_io(rt)? {
                    trace_poll_io("pending-client-fetch-sleep:end", "fetch-progressed=true");
                    return Ok(true);
                }
                if crate::crypto::poll_async_crypto(rt)? {
                    trace_poll_io("pending-client-fetch-sleep:end", "crypto-progressed=true");
                    return Ok(true);
                }
                if crate::http2_client::client_poll_io(rt)? {
                    trace_poll_io("pending-client-fetch-sleep:end", "http2-progressed=true");
                    return Ok(true);
                }
                let started = std::time::Instant::now();
                let _ =
                    rt.wait_agent_wake_timeout(observed, std::time::Duration::from_secs(1));
                crate::node_stubs::node_timing_record_idle_wait(rt, started.elapsed());
                trace_poll_io("pending-client-fetch-sleep:end", "progressed=true");
                return Ok(true);
            }
            trace_poll_io("exit", "progressed=false");
            return Ok(false);
        }
        for entry in entries {

            let root_key = pending_root_key(entry.id);
            let promise = entry.promise;
            let callback = entry.callback;
            match entry.op {
                FsOp::Read {
                    path,
                    encoding,
                    options,
                } => {
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "fs.readFile completion",
                        Vec::new(),
                        move |rt| {
                        let trace_start =
                            fs_completion_trace_enabled().then(std::time::Instant::now);
                        trace_fs_completion(
                            "enter",
                            entry.id,
                            &path,
                            format!(
                                "encoding={} callback={}",
                                encoding.as_deref().unwrap_or("<buffer>"),
                                callback.is_some()
                            ),
                        );

                        if let Err(error) = check_fs(rt, caps::FsOp::Read(path.clone().into())) {
                            let error = fs_error_from_runtime(rt, error);
                            if callback.is_some() {
                                call_node_callback(rt, callback, vec![error], Some(&root_key))?;
                            } else {
                                reject_promise(rt, promise, error);
                            }
                            rt.release_host_roots(&root_key);
                            trace_fs_completion("reject-permission", entry.id, &path, "");
                            return Ok(());
                        }
                        if let Some(error) = fs_readfile_too_large(rt, &path) {
                            let error = fs_error_from_runtime(rt, error);
                            if callback.is_some() {
                                call_node_callback(rt, callback, vec![error], Some(&root_key))?;
                            } else {
                                reject_promise(rt, promise, error);
                            }
                            rt.release_host_roots(&root_key);
                            trace_fs_completion("reject-too-large", entry.id, &path, "");
                            return Ok(());
                        }
                        match std::fs::read(&path) {
                            Ok(bytes) => {
                                trace_fs_completion(
                                    "read-ok",
                                    entry.id,
                                    &path,
                                    format!("bytes={}", bytes.len()),
                                );
                                let v = match readfile_value_with_caller_buffer(
                                    rt,
                                    &bytes,
                                    options.as_ref(),
                                    encoding.as_deref(),
                                ) {
                                    Ok(value) => value,
                                    Err(error) => {
                                        let error = fs_error_from_runtime(rt, error);
                                        if callback.is_some() {
                                            call_node_callback(rt, callback, vec![error], Some(&root_key))?;
                                        } else {
                                            reject_promise(rt, promise, error);
                                        }
                                        rt.release_host_roots(&root_key);
                                        return Ok(());
                                    }
                                };
                                trace_fs_completion(
                                    "value-ok",
                                    entry.id,
                                    &path,
                                    format!("bytes={}", bytes.len()),
                                );
                                resolve_promise(rt, promise, v.clone());
                                trace_fs_completion("promise-resolved", entry.id, &path, "");
                                call_node_callback(rt, callback, vec![Value::Null, v], Some(&root_key))?;
                                trace_fs_completion("callback-called", entry.id, &path, "");
                            }
                            Err(e) => {
                                trace_fs_completion(
                                    "read-err",
                                    entry.id,
                                    &path,
                                    format!("error={}", e),
                                );

                                let t = if io_err_code(&e) == "EISDIR" {
                                    fs_io_throw(rt, "read", e)
                                } else {
                                    fs_throw(rt, "open", &path, e)
                                };
                                let err = fs_error_from_runtime(rt, t);
                                if callback.is_some() {
                                    call_node_callback(rt, callback, vec![err], Some(&root_key))?;
                                    trace_fs_completion("callback-called", entry.id, &path, "");
                                } else {
                                    reject_promise(rt, promise, err);
                                    trace_fs_completion("promise-rejected", entry.id, &path, "");
                                }
                            }
                        }
                        rt.release_host_roots(&root_key);
                        let detail = trace_start
                            .map(|t| {
                                format!("elapsed_ms={:.3}", t.elapsed().as_secs_f64() * 1000.0)
                            })
                            .unwrap_or_default();
                        trace_fs_completion("release", entry.id, &path, detail);
                            Ok(())
                        },
                    );
                }
                FsOp::ReadFd {
                    fd,
                    encoding,
                    options,
                } => {
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "fs.readFile(fd) completion",
                        Vec::new(),
                        move |rt| {
                        use std::io::Read as _;

                        let mut buf = Vec::new();
                        let outcome: Option<std::io::Result<usize>> =
                            match rt.node_fs_fd_get_mut(fd) {
                                Some(file) => Some(file.lock().unwrap().read_to_end(&mut buf)),
                                None => None,
                            };
                        match outcome {
                            Some(Ok(_)) => {
                                match readfile_value_with_caller_buffer(
                                    rt,
                                    &buf,
                                    options.as_ref(),
                                    encoding.as_deref(),
                                ) {
                                    Ok(v) => {
                                        resolve_promise(rt, promise, v.clone());
                                        call_node_callback(rt, callback, vec![Value::Null, v], Some(&root_key))?;
                                    }
                                    Err(error) => {
                                        let error = fs_error_from_runtime(rt, error);
                                        if callback.is_some() {
                                            call_node_callback(rt, callback, vec![error], Some(&root_key))?;
                                        } else {
                                            reject_promise(rt, promise, error);
                                        }
                                    }
                                }
                            }
                            other => {
                                let t = match other {
                                    Some(Err(e)) => fs_io_throw(rt, "read", e),
                                    _ => RuntimeError::Thrown(fs_error_object_full(
                                        rt,
                                        "EBADF",
                                        "EBADF: bad file descriptor, fstat",
                                        Some("fstat"),
                                        None,
                                    )),
                                };
                                let err = fs_error_from_runtime(rt, t);
                                if callback.is_some() {
                                    call_node_callback(rt, callback, vec![err], Some(&root_key))?;
                                } else {
                                    reject_promise(rt, promise, err);
                                }
                            }
                        }
                        rt.release_host_roots(&root_key);
                            Ok(())
                        },
                    );
                }
                FsOp::Write {
                    path,
                    data,
                    flag,
                    mode,
                } => {
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "fs.writeFile completion",
                        Vec::new(),
                        move |rt| {
                        let mut options = std::fs::OpenOptions::new();
                        match flag.as_str() {
                            "w" => { options.write(true).create(true).truncate(true); }
                            "w+" => { options.read(true).write(true).create(true).truncate(true); }
                            "wx" => { options.write(true).create_new(true); }
                            "wx+" => { options.read(true).write(true).create_new(true); }
                            "a" => { options.append(true).create(true); }
                            "a+" => { options.read(true).append(true).create(true); }
                            "ax" => { options.append(true).create_new(true); }
                            "ax+" => { options.read(true).append(true).create_new(true); }
                            _ => { options.write(true).create(true).truncate(true); }
                        }
                        #[cfg(unix)]
                        if let Some(mode) = mode {
                            use std::os::unix::fs::OpenOptionsExt;
                            options.mode(mode);
                        }
                        match options.open(&path) {
                            Ok(mut file) => match std::io::Write::write_all(&mut file, &data) {
                                Ok(()) => {
                                    resolve_promise(rt, promise, Value::Undefined);
                                    call_node_callback(rt, callback, vec![Value::Null], Some(&root_key))?;
                                }
                                Err(e) => {
                                    let error = fs_io_throw(rt, "write", e);
                                    let err = fs_error_from_runtime(rt, error);
                                    if callback.is_some() {
                                        call_node_callback(rt, callback, vec![err], Some(&root_key))?;
                                    } else {
                                        reject_promise(rt, promise, err);
                                    }
                                }
                            },
                            Err(e) => {
                                let t = fs_throw(rt, "open", &path, e);
                                let err = fs_error_from_runtime(rt, t);
                                if callback.is_some() {
                                    call_node_callback(rt, callback, vec![err], Some(&root_key))?;
                                } else {
                                    reject_promise(rt, promise, err);
                                }
                            }
                        }
                        rt.release_host_roots(&root_key);
                            Ok(())
                        },
                    );
                }
                FsOp::ReadDir {
                    path,
                    with_file_types,
                    recursive,
                } => {
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "fs.readdir completion",
                        Vec::new(),
                        move |rt| {
                        match collect_readdir(std::path::Path::new(&path), recursive) {
                            Ok(entries) => {
                                let arr = rt.alloc_object(Object::new_array());
                                for (i, (rel, parent, name, ft)) in entries.iter().enumerate() {
                                    let val = if with_file_types {
                                        Value::Object(dirent_object(rt, name, parent, Some(*ft)))
                                    } else {
                                        Value::String(Rc::new(
                                            rusty_js_runtime::value::JsString::from(rel.clone()),
                                        ))
                                    };
                                    rt.object_set(arr, i.to_string(), val);
                                }
                                rt.object_set(arr, "length".into(), Value::Number(entries.len() as f64));
                                let result = Value::Object(arr);
                                resolve_promise(rt, promise, result.clone());
                                call_node_callback(rt, callback, vec![Value::Null, result], Some(&root_key))?;
                            }
                            Err(e) => {
                                let t = fs_io_throw(rt, "scandir", e);
                                let err = fs_error_from_runtime(rt, t);
                                if callback.is_some() {
                                    call_node_callback(rt, callback, vec![err], Some(&root_key))?;
                                } else {
                                    reject_promise(rt, promise, err);
                                }
                            }
                        }
                        rt.release_host_roots(&root_key);
                            Ok(())
                        },
                    );
                }
                FsOp::Exists { path } => {
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "fs.exists completion",
                        Vec::new(),
                        move |rt| {
                            let ok = std::path::Path::new(&path).exists();
                            resolve_promise(rt, promise, Value::Boolean(ok));
                            call_node_callback(rt, callback, vec![Value::Boolean(ok)], Some(&root_key))?;
                            rt.release_host_roots(&root_key);
                            Ok(())
                        },
                    );
                }
            }
        }
        Ok(true)
    })));
}

fn readfile_value_with_caller_buffer(
    rt: &mut Runtime,
    bytes: &[u8],
    options: Option<&Value>,
    encoding: Option<&str>,
) -> Result<Value, RuntimeError> {
    let Some(Value::Object(options)) = options else {
        return Ok(bytes_to_value(rt, bytes, encoding));
    };
    let buffer_option = read_stream_option(rt, *options, "buffer")?;
    if matches!(buffer_option, Value::Undefined) {
        return Ok(bytes_to_value(rt, bytes, encoding));
    }

    let buffer = match buffer_option {
        Value::Object(buffer) if rt.typed_array_view_bytes(buffer).is_some() => buffer,
        factory if rt.is_callable(&factory) => {
            let produced = rt.call_function(
                factory,
                Value::Undefined,
                vec![Value::Number(bytes.len() as f64)],
            )?;
            match produced {
                Value::Object(buffer) if rt.typed_array_view_bytes(buffer).is_some() => buffer,
                _ => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"buffer\" option must return an instance of Buffer, TypedArray, or DataView",
                    ))
                }
            }
        }
        _ => {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"buffer\" option must be an instance of Buffer, TypedArray, or DataView, or a function",
            ))
        }
    };
    let capacity = rt
        .typed_array_view_bytes(buffer)
        .map(|view| view.len())
        .unwrap_or(0);
    if capacity < bytes.len() {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_VALUE",
            "The provided buffer is too small for the file contents",
        ));
    }
    for (index, byte) in bytes.iter().enumerate() {
        rt.object_set(buffer, index.to_string(), Value::Number(*byte as f64));
    }
    let used = if bytes.len() < capacity {
        let subarray = rt.object_get(buffer, "subarray");
        rt.call_function(
            subarray,
            Value::Object(buffer),
            vec![Value::Number(0.0), Value::Number(bytes.len() as f64)],
        )?
    } else {
        Value::Object(buffer)
    };
    match encoding {
        Some(encoding) if !encoding.eq_ignore_ascii_case("buffer") => {
            Ok(bytes_to_value(rt, bytes, Some(encoding)))
        }
        _ => Ok(used),
    }
}

fn bytes_to_value(rt: &mut Runtime, bytes: &[u8], encoding: Option<&str>) -> Value {
    match encoding {
        Some(e) if e.eq_ignore_ascii_case("buffer") => {
            crate::node_stubs::intrinsic_buffer_from_bytes(rt, bytes)
        }
        Some(e) if matches!(e, "utf-8" | "utf8") => Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(String::from_utf8_lossy(bytes).into_owned()),
        )),

        Some(e) if matches!(e.to_ascii_lowercase().as_str(), "latin1" | "binary") => {
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                bytes.iter().map(|byte| *byte as char).collect::<String>(),
            )))
        }

        Some(enc) => {
            let buf = crate::node_stubs::intrinsic_buffer_from_bytes(rt, bytes);
            if let Value::Object(bid) = &buf {
                let ts = rt.object_get(*bid, "toString");
                if rt.is_callable(&ts) {
                    let encv = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(enc)));
                    if let Ok(s @ Value::String(_)) = rt.call_function(ts, buf.clone(), vec![encv])
                    {
                        return s;
                    }
                }
            }
            buf
        }
        _ => {

            crate::node_stubs::intrinsic_buffer_from_bytes(rt, bytes)
        }
    }
}

fn bytes_to_value_owned(rt: &mut Runtime, bytes: Vec<u8>, encoding: Option<&str>) -> Value {
    match encoding {
        None | Some("buffer") => crate::node_stubs::intrinsic_buffer_from_owned_bytes(rt, bytes),
        Some(encoding) if encoding.eq_ignore_ascii_case("buffer") => {
            crate::node_stubs::intrinsic_buffer_from_owned_bytes(rt, bytes)
        }
        _ => bytes_to_value(rt, &bytes, encoding),
    }
}

fn decode_string_by_encoding(s: &str, enc: &str) -> Vec<u8> {
    match enc.to_ascii_lowercase().as_str() {
        "hex" => {
            let b = s.as_bytes();
            let mut out = Vec::with_capacity(b.len() / 2);
            let mut i = 0;
            while i + 1 < b.len() {
                match ((b[i] as char).to_digit(16), (b[i + 1] as char).to_digit(16)) {
                    (Some(h), Some(l)) => {
                        out.push(((h << 4) | l) as u8);
                        i += 2;
                    }
                    _ => break,
                }
            }
            out
        }
        "base64" | "base64url" => {

            let mut lut = [255u8; 128];
            for (i, c) in b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
                .iter()
                .enumerate()
            {
                lut[*c as usize] = i as u8;
            }
            lut[b'-' as usize] = 62;
            lut[b'_' as usize] = 63;
            let mut out = Vec::with_capacity(s.len() * 3 / 4);
            let (mut buf, mut bits) = (0u32, 0u32);
            for c in s.bytes() {
                if c == b'=' {
                    break;
                }
                if c >= 128 || lut[c as usize] == 255 {
                    continue;
                }
                buf = (buf << 6) | lut[c as usize] as u32;
                bits += 6;
                if bits >= 8 {
                    bits -= 8;
                    out.push(((buf >> bits) & 0xff) as u8);
                }
            }
            out
        }
        "latin1" | "binary" => s.chars().map(|c| c as u8).collect(),
        "ascii" => s.chars().map(|c| (c as u32 & 0x7f) as u8).collect(),
        "ucs2" | "ucs-2" | "utf16le" | "utf-16le" => {
            s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
        }

        _ => s.as_bytes().to_vec(),
    }
}

fn value_to_bytes(rt: &Runtime, v: &Value, encoding: Option<&str>) -> Vec<u8> {

    if let Some(enc) = encoding {
        if !matches!(v, Value::Object(_)) {
            return decode_string_by_encoding(
                rusty_js_runtime::abstract_ops::to_string(v).as_str(),
                enc,
            );
        }
    }
    match v {
        Value::String(s) => s.as_bytes().to_vec(),
        Value::Object(id) => {
            if let Some(bytes) = rt.typed_array_view_bytes(*id) {
                return bytes;
            }

            let len = match rt.object_get(*id, "length") {
                Value::Number(n) => n as usize,
                _ => 0,
            };
            let mut out = Vec::with_capacity(len);
            for i in 0..len {
                let b = match rt.object_get(*id, &i.to_string()) {
                    Value::Number(n) => n as u8,
                    _ => 0,
                };
                out.push(b);
            }
            out
        }
        other => rusty_js_runtime::abstract_ops::to_string(other)
            .as_str()
            .as_bytes()
            .to_vec(),
    }
}

fn required_fs_write_data_bytes(
    rt: &mut Runtime,
    value: Option<&Value>,
    encoding: Option<&str>,
    argument: &str,
    operation: &str,
) -> Result<Vec<u8>, RuntimeError> {
    let valid = matches!(value, Some(Value::String(_)))
        || matches!(value, Some(Value::Object(id)) if rt.typed_array_view_bytes(*id).is_some());
    if valid {
        return Ok(value_to_bytes(
            rt,
            value.expect("validated fs write data"),
            encoding,
        ));
    }
    let received = match value {
        None | Some(Value::Undefined) => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Boolean(_)) => "type boolean",
        Some(Value::Number(_)) => "type number",
        Some(Value::String(_)) => unreachable!("strings are valid fs write data"),
        Some(Value::Symbol(_)) => "type symbol",
        Some(Value::Object(_)) => "an instance of Object",
        _ => "an invalid value",
    };
    let message = format!(
        "The \"{argument}\" argument must be of type string or an instance of Buffer, TypedArray, or DataView. Received {received}"
    );
    if let Some(error) = rusty_js_runtime::intrinsics::make_error_instance(
        rt,
        "TypeError",
        &format!("ERR_INVALID_ARG_TYPE: {message}"),
    ) {
        rt.object_set(
            error,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "ERR_INVALID_ARG_TYPE",
            ))),
        );
        return Err(RuntimeError::Thrown(Value::Object(error)));
    }
    Err(RuntimeError::TypeError(format!(
        "{operation}: ERR_INVALID_ARG_TYPE: {message}"
    )))
}

fn promises_write_file_bytes(
    rt: &mut Runtime,
    value: Option<&Value>,
    encoding: Option<&str>,
) -> Result<Vec<u8>, RuntimeError> {
    let Some(value) = value else {
        return required_fs_write_data_bytes(rt, value, encoding, "data", "writeFile");
    };
    if matches!(value, Value::String(_))
        || matches!(value, Value::Object(id) if rt.typed_array_view_bytes(*id).is_some())
    {
        return required_fs_write_data_bytes(rt, Some(value), encoding, "data", "writeFile");
    }
    let Value::Object(source) = value else {
        return required_fs_write_data_bytes(rt, Some(value), encoding, "data", "writeFile");
    };
    let iter_method = rt.get_method(&Value::Object(*source), "@@iterator")?;
    if !rt.is_callable(&iter_method) {
        return required_fs_write_data_bytes(rt, Some(value), encoding, "data", "writeFile");
    }
    let Value::Object(iter) = rt.call_function(iter_method, Value::Object(*source), Vec::new())?
    else {
        return Err(RuntimeError::TypeError(
            "writeFile iterator is not an object".into(),
        ));
    };
    let next = rt.get_method(&Value::Object(iter), "next")?;
    if !rt.is_callable(&next) {
        return Err(RuntimeError::TypeError(
            "writeFile iterator next is not callable".into(),
        ));
    }
    let mut bytes = Vec::new();
    for _ in 0..1_000_000 {
        let Value::Object(step) =
            rt.call_function(next.clone(), Value::Object(iter), Vec::new())?
        else {
            return Err(RuntimeError::TypeError(
                "writeFile iterator result is not an object".into(),
            ));
        };
        if matches!(
            rt.spec_get(&Value::Object(step), "done")?,
            Value::Boolean(true)
        ) {
            return Ok(bytes);
        }
        let chunk = rt.spec_get(&Value::Object(step), "value")?;
        bytes.extend(required_fs_write_data_bytes(
            rt,
            Some(&chunk),
            encoding,
            "data",
            "writeFile",
        )?);
    }
    Err(RuntimeError::TypeError(
        "writeFile iterator exceeded the bounded operation budget".into(),
    ))
}

pub fn make_internal_sync_write_stream_module(rt: &mut Runtime) -> ObjectRef {
    let writable_proto = match rt.global_get("stream") {
        Value::Object(stream) => match rt.object_get(stream, "Writable") {
            Value::Object(ctor) => match rt.object_get(ctor, "prototype") {
                Value::Object(proto) => Some(proto),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    };
    let prototype = new_object(rt);
    if let Some(parent) = writable_proto {
        rt.set_object_prototype_internal(prototype, Some(parent));
    }
    let ctor = make_callable_rooted(rt, "SyncWriteStream", vec![prototype], move |rt, args| {
        let fd = match args.first() {
            Some(Value::Number(fd)) if fd.is_finite() => *fd as i32,
            _ => -1,
        };
        let auto_close = match args.get(1) {
            Some(Value::Object(options)) => {
                !matches!(rt.object_get(*options, "autoClose"), Value::Boolean(false))
            }
            _ => true,
        };
        let stream = crate::stream::make_stream_instance(
            rt,
            None,
            None,
            "Writable",
            Some(prototype),
            None,
            false,
            None,
        );
        rt.object_set(stream, "fd".into(), Value::Number(fd as f64));
        rt.object_set(stream, "readable".into(), Value::Boolean(false));
        rt.object_set(stream, "autoClose".into(), Value::Boolean(auto_close));

        let write = make_callable_rooted(
            rt,
            "SyncWriteStream._write",
            vec![stream],
            move |rt, args| {
                use std::io::Write;
                let callback = args.get(2).cloned().unwrap_or(Value::Undefined);
                let result = (|| -> Result<(), RuntimeError> {
                    let data = required_fs_write_data_bytes(
                        rt,
                        args.first(),
                        None,
                        "chunk",
                        "SyncWriteStream._write",
                    )?;
                    let fd = match rt.object_get(stream, "fd") {
                        Value::Number(fd) => fd as i32,
                        _ => -1,
                    };
                    let file = rt.node_fs_fd_get_mut(fd).ok_or_else(|| {
                        RuntimeError::TypeError("SyncWriteStream._write: EBADF".to_string())
                    })?;
                    let result = file.lock().unwrap().write_all(&data).map_err(|error| {
                        RuntimeError::TypeError(format!("SyncWriteStream._write: {error}"))
                    });
                    result
                })();
                if rt.is_callable(&callback) {
                    let callback_args = match result {
                        Ok(()) => Vec::new(),
                        Err(RuntimeError::Thrown(error)) => vec![error],
                        Err(_) => vec![Value::String(Rc::new(
                            rusty_js_runtime::value::JsString::from("SyncWriteStream write failed"),
                        ))],
                    };
                    crate::host_callback::deliver_user_callback(
                        rt,
                        callback,
                        Value::Object(stream),
                        callback_args,
                        None,
                    )?;
                }
                Ok(Value::Undefined)
            },
        );
        rt.object_set(stream, "_write".into(), Value::Object(write));

        let destroy = make_callable_rooted(
            rt,
            "SyncWriteStream._destroy",
            vec![stream],
            move |rt, args| {
                let callback = args.get(1).cloned().unwrap_or(Value::Undefined);
                if matches!(rt.object_get(stream, "autoClose"), Value::Boolean(true)) {
                    if let Value::Number(fd) = rt.object_get(stream, "fd") {
                        let _ = rt.node_fs_fd_remove(fd as i32);
                    }
                }
                rt.object_set(stream, "fd".into(), Value::Null);
                if rt.is_callable(&callback) {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        callback,
                        Value::Object(stream),
                        Vec::new(),
                        None,
                    )?;
                }
                Ok(Value::Undefined)
            },
        );
        rt.object_set(stream, "_destroy".into(), Value::Object(destroy));

        let destroy_soon = make_callable_rooted(
            rt,
            "SyncWriteStream.destroySoon",
            vec![stream],
            move |rt, _args| {
                let destroy = rt.object_get(stream, "destroy");
                if rt.is_callable(&destroy) {
                    rt.call_function(destroy, Value::Object(stream), Vec::new())
                } else {
                    Ok(Value::Object(stream))
                }
            },
        );
        rt.object_set(stream, "destroySoon".into(), Value::Object(destroy_soon));
        Ok(Value::Object(stream))
    });
    rt.set_own_frozen_property(ctor, "prototype".into(), Value::Object(prototype));
    rt.obj_mut(prototype)
        .set_own_internal("constructor".into(), Value::Object(ctor));
    ctor
}

pub fn make_internal_fs_promises_module(rt: &mut Runtime) -> ObjectRef {
    let module = new_object(rt);
    if let Value::Object(fs) = rt.global_get("fs") {

        let file_handle = rt.object_get(fs, "__cruft_file_handle_ctor");
        if !matches!(file_handle, Value::Undefined) {
            rt.object_set(module, "FileHandle".into(), file_handle);
        }
    }
    module
}

fn arg_encoding(rt: &Runtime, args: &[Value], i: usize) -> Option<String> {
    match args.get(i) {
        Some(Value::String(s)) => Some(s.as_str().to_string()),

        Some(Value::Object(id)) => match rt.object_get(*id, "encoding") {
            Value::String(s) => Some(s.as_str().to_string()),
            _ => None,
        },
        _ => None,
    }
}

fn validate_fs_encoding_arg(
    rt: &mut Runtime,
    args: &[Value],
    i: usize,
    operation: &str,
) -> Result<(), RuntimeError> {
    let Some(encoding) = arg_encoding(rt, args, i) else {
        return Ok(());
    };
    let recognized = matches!(
        encoding.to_ascii_lowercase().as_str(),
        "utf8"
            | "utf-8"
            | "utf16le"
            | "utf-16le"
            | "ucs2"
            | "ucs-2"
            | "ucs-2le"
            | "latin1"
            | "binary"
            | "ascii"
            | "base64"
            | "base64url"
            | "hex"
            | "buffer"
    );
    if recognized {
        return Ok(());
    }

    let message =
        format!("The value \"{encoding}\" is invalid for option \"encoding\" in {operation}");
    if let Some(error) =
        rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", &message)
    {
        rt.object_set(
            error,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "ERR_INVALID_ARG_VALUE",
            ))),
        );
        return Err(RuntimeError::Thrown(Value::Object(error)));
    }
    Err(RuntimeError::TypeError(format!(
        "ERR_INVALID_ARG_VALUE: {message}"
    )))
}

fn validate_opendir_encoding(rt: &mut Runtime, args: &[Value]) -> Result<(), RuntimeError> {
    let Some(encoding) = arg_encoding(rt, args, 1) else {
        return Ok(());
    };
    if matches!(
        encoding.to_ascii_lowercase().as_str(),
        "utf8"
            | "utf-8"
            | "utf16le"
            | "utf-16le"
            | "ucs2"
            | "ucs-2"
            | "ucs-2le"
            | "latin1"
            | "binary"
            | "ascii"
            | "base64"
            | "base64url"
            | "hex"
    ) {
        return Ok(());
    }
    Err(crate::node_stubs::node_code_error(
        rt,
        "TypeError",
        "ERR_INVALID_ARG_VALUE",
        &format!("The argument 'encoding' is invalid encoding. Received '{encoding}'"),
    ))
}

fn validate_whole_file_read_signal(rt: &mut Runtime, args: &[Value]) -> Result<(), RuntimeError> {
    let Some(Value::Object(options)) = args.get(1) else {
        return Ok(());
    };
    let signal = rt.spec_get(&Value::Object(*options), "signal")?;
    if matches!(signal, Value::Undefined) {
        return Ok(());
    }
    let is_abort_signal = match signal {
        Value::Object(signal) => rt
            .spec_get(&Value::Object(signal), "addEventListener")
            .is_ok_and(|listener| rt.is_callable(&listener)),
        _ => false,
    };
    if is_abort_signal {
        return Ok(());
    }
    Err(crate::node_stubs::node_code_error(
        rt,
        "TypeError",
        "ERR_INVALID_ARG_TYPE",
        "The \"options.signal\" property must be an instance of AbortSignal",
    ))
}

fn validate_promises_watch_args(rt: &mut Runtime, args: &[Value]) -> Result<(), RuntimeError> {
    require_watch_path(rt, args)?;
    let Some(options) = args.get(1) else {
        return Ok(());
    };
    let Value::Object(options) = options else {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"options\" argument must be of type object",
        ));
    };
    for name in ["persistent", "recursive"] {
        let value = read_stream_option(rt, *options, name)?;
        if !matches!(value, Value::Undefined | Value::Boolean(_)) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"options.{name}\" property must be of type boolean"),
            ));
        }
    }
    let encoding = read_stream_option(rt, *options, "encoding")?;
    if !matches!(encoding, Value::Undefined | Value::String(_)) {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_VALUE",
            "The \"options.encoding\" property must be a string",
        ));
    }
    let signal = read_stream_option(rt, *options, "signal")?;
    let valid_signal = matches!(signal, Value::Undefined)
        || matches!(signal, Value::Object(signal) if rt.is_callable(&rt.object_get(signal, "addEventListener")));
    if !valid_signal {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"options.signal\" property must be an instance of AbortSignal",
        ));
    }
    let max_queue = read_stream_option(rt, *options, "maxQueue")?;
    let valid_max_queue = matches!(max_queue, Value::Undefined)
        || matches!(max_queue, Value::Number(n) if n.is_finite() && n >= 1.0 && n.fract() == 0.0);
    if !valid_max_queue {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"options.maxQueue\" property must be a positive integer",
        ));
    }
    let overflow = read_stream_option(rt, *options, "overflow")?;
    let valid_overflow = matches!(overflow, Value::Undefined)
        || matches!(overflow, Value::String(ref value) if matches!(value.as_str(), "ignore" | "throw"));
    if !valid_overflow {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_VALUE",
            "The \"options.overflow\" property must be 'ignore' or 'throw'",
        ));
    }
    Ok(())
}

fn is_access_denied(rt: &Runtime, error: &RuntimeError) -> Option<Value> {
    let RuntimeError::Thrown(Value::Object(id)) = error else {
        return None;
    };
    match rt.object_get(*id, "code") {
        Value::String(code) if code.as_str() == "ERR_ACCESS_DENIED" => Some(Value::Object(*id)),
        _ => None,
    }
}

fn wrap_fs_permission_async_mouth(
    rt: &mut Runtime,
    holder: ObjectRef,
    name: &'static str,
    promise_mode: bool,
) {
    let receiver = rt.object_get(holder, name);
    let Value::Object(receiver_id) = receiver else {
        return;
    };
    if !rt.is_callable(&receiver) {
        return;
    }
    let native = rt.object_get(receiver_id, "native");
    let wrapper = make_callable_rooted(rt, name, vec![receiver_id, holder], move |rt, args| {
        let result = rt.call_function(
            Value::Object(receiver_id),
            Value::Object(holder),
            args.to_vec(),
        );
        let error = match result {
            Ok(value) => return Ok(value),
            Err(error) => error,
        };
        let Some(denial) = is_access_denied(rt, &error) else {
            return Err(error);
        };
        if promise_mode {
            if let Value::Object(promise_ctor) = rt.global_get("Promise") {
                let reject = rt.object_get(promise_ctor, "reject");
                if rt.is_callable(&reject) {
                    return rt.call_function(reject, Value::Object(promise_ctor), vec![denial]);
                }
            }
            return Err(error);
        }
        match args.last() {
            Some(Value::Object(callback)) if rt.is_callable(&Value::Object(*callback)) => {
                let callback = *callback;
                let mut roots = vec![callback];
                if let Value::Object(denial_id) = denial {
                    roots.push(denial_id);
                }
                rt.enqueue_microtask_rooted("fs permission denial callback", roots, move |rt| {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        Value::Object(callback),
                        Value::Undefined,
                        vec![denial.clone()],
                        None,
                    )
                    .map(|_| ())
                });
                Ok(Value::Undefined)
            }
            _ => Err(error),
        }
    });
    if !matches!(native, Value::Undefined) {
        rt.object_set(wrapper, "native".into(), native);
    }
    rt.object_set(holder, name.into(), Value::Object(wrapper));
}

fn wrap_fs_permission_promise_path_mouth(
    rt: &mut Runtime,
    holder: ObjectRef,
    name: &'static str,
    read: bool,
) {
    let receiver = rt.object_get(holder, name);
    let Value::Object(receiver_id) = receiver else {
        return;
    };
    if !rt.is_callable(&receiver) {
        return;
    }
    let native = rt.object_get(receiver_id, "native");
    let wrapper = make_callable_rooted(rt, name, vec![receiver_id, holder], move |rt, args| {
        if !path_close_is_explicit_handle_or_fd(rt, args.first().unwrap_or(&Value::Undefined)) {
            let path = arg_path_or_url(rt, args, 0);
            let operation = if read {
                caps::FsOp::Read(path.into())
            } else {
                caps::FsOp::Write(path.into())
            };
            if let Err(error) = check_fs(rt, operation) {
                let promise = new_promise(rt);
                let reason = fs_error_from_runtime(rt, error);
                reject_promise(rt, promise, reason);
                return Ok(Value::Object(promise));
            }
        }
        rt.call_function(
            Value::Object(receiver_id),
            Value::Object(holder),
            args.to_vec(),
        )
    });
    if !matches!(native, Value::Undefined) {
        rt.object_set(wrapper, "native".into(), native);
    }
    rt.object_set(holder, name.into(), Value::Object(wrapper));
}

fn wrap_fs_trace_async_mouth(
    rt: &mut Runtime,
    holder: ObjectRef,
    name: &'static str,
    uv_names: &'static [&'static str],
) {
    let receiver = rt.object_get(holder, name);
    let Value::Object(receiver_id) = receiver else {
        return;
    };
    if !rt.is_callable(&receiver) {
        return;
    }
    let native = rt.object_get(receiver_id, "native");
    let wrapper = make_callable_rooted(rt, name, vec![receiver_id, holder], move |rt, args| {
        for uv_name in uv_names {
            crate::node_stubs::trace_fs_async(uv_name);
        }
        rt.call_function(
            Value::Object(receiver_id),
            Value::Object(holder),
            args.to_vec(),
        )
    });
    if !matches!(native, Value::Undefined) {
        rt.object_set(wrapper, "native".into(), native);
    }
    rt.object_set(holder, name.into(), Value::Object(wrapper));
}

fn wrap_fs_encoding_mouth(
    rt: &mut Runtime,
    fs: ObjectRef,
    name: &'static str,
    encoding_index: usize,
) {
    let receiver = rt.object_get(fs, name);
    if !rt.is_callable(&receiver) {
        return;
    }
    let roots = match &receiver {
        Value::Object(id) => vec![*id],
        _ => Vec::new(),
    };
    let native = match &receiver {
        Value::Object(id) => rt.object_get(*id, "native"),
        _ => Value::Undefined,
    };
    let wrapper = make_callable_rooted(rt, name, roots, move |rt, args| {
        validate_fs_encoding_arg(rt, args, encoding_index, name)?;
        if matches!(name, "readFile" | "readFileSync") {
            validate_whole_file_read_signal(rt, args)?;
        }
        rt.call_function(receiver.clone(), Value::Object(fs), args.to_vec())
    });

    if !matches!(native, Value::Undefined) {
        rt.object_set(wrapper, "native".into(), native);
    }
    rt.object_set(fs, name.into(), Value::Object(wrapper));
}

fn stat_throw_if_no_entry(
    rt: &mut Runtime,
    args: &[Value],
    i: usize,
) -> Result<bool, RuntimeError> {
    let Some(Value::Object(options)) = args.get(i) else {
        return Ok(true);
    };
    Ok(!matches!(
        read_stream_option(rt, *options, "throwIfNoEntry")?,
        Value::Boolean(false)
    ))
}

fn stat_bigint(rt: &mut Runtime, args: &[Value], i: usize) -> Result<bool, RuntimeError> {
    let Some(Value::Object(options)) = args.get(i) else {
        return Ok(false);
    };
    Ok(matches!(
        read_stream_option(rt, *options, "bigint")?,
        Value::Boolean(true)
    ))
}

fn fs_abort_error(rt: &mut Runtime, cause: Value) -> Value {
    let error =
        rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", "The operation was aborted")
            .map(Value::Object)
            .unwrap_or_else(|| {
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "The operation was aborted",
                )))
            });
    if let Value::Object(error) = error {
        rt.object_set(
            error,
            "name".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "AbortError",
            ))),
        );
        rt.object_set(
            error,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "ABORT_ERR",
            ))),
        );
        if !matches!(cause, Value::Undefined) {
            rt.object_set(error, "cause".into(), cause);
        }
        Value::Object(error)
    } else {
        error
    }
}

fn stat_aborted_signal(rt: &mut Runtime, args: &[Value], index: usize) -> Option<Value> {
    let Value::Object(options) = args.get(index)? else {
        return None;
    };
    let Value::Object(signal) = rt.object_get(*options, "signal") else {
        return None;
    };
    if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
        Some(fs_abort_error(rt, rt.object_get(signal, "reason")))
    } else {
        None
    }
}

const FS_LISTENERS_SLOT: &str = "__fs_listeners";

fn remove_fs_listener_from_registry(
    rt: &mut Runtime,
    registry: ObjectRef,
    event: &str,
    listener: &Value,
) {
    let Value::Object(arr) = rt.object_get(registry, event) else {
        return;
    };
    let len = rt.array_length(arr);
    for index in (0..len).rev() {
        if rt.object_get(arr, &index.to_string()) != *listener {
            continue;
        }
        for cursor in index..len.saturating_sub(1) {
            let next = rt.object_get(arr, &(cursor + 1).to_string());
            rt.object_set(arr, cursor.to_string(), next);
        }
        if len > 0 {
            rt.object_set(arr, (len - 1).to_string(), Value::Undefined);
            rt.object_set(arr, "length".into(), Value::Number((len - 1) as f64));
        }
        return;
    }
}

fn fs_buffer_from_bytes(rt: &mut Runtime, bytes: &[u8]) -> Value {

    crate::node_stubs::intrinsic_buffer_from_bytes(rt, bytes)
}

fn install_fs_emitter(rt: &mut Runtime, obj: ObjectRef) {
    let registry = new_object(rt);
    rt.set_engine_sentinel(obj, FS_LISTENERS_SLOT, Value::Object(registry));
    let once_registry = new_object(rt);
    rt.set_engine_sentinel(
        obj,
        "__cruft_fs_once_listeners",
        Value::Object(once_registry),
    );
    let on_impl = |rt: &mut Runtime, args: &[Value]| -> Result<Value, RuntimeError> {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let event = match args.first() {
            Some(v) => value_to_string_lossy(rt, v),
            None => String::new(),
        };
        let listener = args.get(1).cloned().unwrap_or(Value::Undefined);
        if !rt.is_callable(&listener) {
            return Ok(Value::Object(this));
        }
        let registry = match rt.object_get(this, FS_LISTENERS_SLOT) {
            Value::Object(id) => id,
            _ => return Ok(Value::Object(this)),
        };
        let arr = match rt.object_get(registry, &event) {
            Value::Object(a) => a,
            _ => {
                let a = rt.alloc_object(Object::new_array());
                rt.object_set(a, "length".into(), Value::Number(0.0));
                rt.object_set(registry, event.clone(), Value::Object(a));
                a
            }
        };
        let len = rt.array_length(arr);
        rt.object_set(arr, len.to_string(), listener.clone());
        rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));

        if let Value::Number(id) = rt.object_get(this, "__watch_id") {
            refresh_watcher_listener_roots(rt, id as u64, listener);
        }
        Ok(Value::Object(this))
    };
    register_method(rt, obj, "on", on_impl);

    register_method(rt, obj, "emit", |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Boolean(false));
        };
        let event = args
            .first()
            .map(|value| value_to_string_lossy(rt, value))
            .unwrap_or_default();
        let count = |rt: &mut Runtime, slot: &str| match rt.object_get(this, slot) {
            Value::Object(registry) => match rt.object_get(registry, &event) {
                Value::Object(listeners) => rt.array_length(listeners),
                _ => 0,
            },
            _ => 0,
        };
        let listeners = count(rt, FS_LISTENERS_SLOT) + count(rt, "__cruft_fs_once_listeners");
        let rest: Vec<Value> = args.iter().skip(1).cloned().collect();
        if listeners == 0 {
            if event == "error" {
                return Err(RuntimeError::Thrown(
                    rest.first().cloned().unwrap_or(Value::Undefined),
                ));
            }
            return Ok(Value::Boolean(false));
        }
        fs_emit(rt, this, &event, rest);
        Ok(Value::Boolean(true))
    });
    register_method(rt, obj, "once", |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let event = args
            .first()
            .map(|value| value_to_string_lossy(rt, value))
            .unwrap_or_default();
        let listener = args.get(1).cloned().unwrap_or(Value::Undefined);
        if !rt.is_callable(&listener) {
            return Ok(Value::Object(this));
        }
        let registry = match rt.object_get(this, "__cruft_fs_once_listeners") {
            Value::Object(registry) => registry,
            _ => return Ok(Value::Object(this)),
        };
        let arr = match rt.object_get(registry, &event) {
            Value::Object(arr) => arr,
            _ => {
                let arr = rt.alloc_object(Object::new_array());
                rt.object_set(arr, "length".into(), Value::Number(0.0));
                rt.object_set(registry, event.clone(), Value::Object(arr));
                arr
            }
        };
        let len = rt.array_length(arr);
        rt.object_set(arr, len.to_string(), listener);
        rt.object_set(arr, "length".into(), Value::Number((len + 1) as f64));
        Ok(Value::Object(this))
    });
    register_method(rt, obj, "addListener", on_impl);
    register_method(rt, obj, "listenerCount", |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Number(0.0));
        };
        let event = args
            .first()
            .map(|value| value_to_string_lossy(rt, value))
            .unwrap_or_default();
        let mut count = 0usize;
        for slot in [FS_LISTENERS_SLOT, "__cruft_fs_once_listeners"] {
            if let Value::Object(registry) = rt.object_get(this, slot) {
                if let Value::Object(listeners) = rt.object_get(registry, &event) {
                    count += rt.array_length(listeners);
                }
            }
        }
        if event == "change" {
            if let Value::Number(id) = rt.object_get(this, "__watch_id") {
                let agent_id = rt.agent_id();
                count += WATCHERS.with(|watchers| {
                    watchers
                        .borrow()
                        .iter()
                        .find(|entry| {
                            entry.agent_id == agent_id
                                && entry.id == id as u64
                                && entry.stat_watcher
                        })
                        .map(|entry| entry.listeners.len())
                        .unwrap_or(0)
                });
            }
        }
        Ok(Value::Number(count as f64))
    });
    register_method(rt, obj, "removeListener", |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let event = args
            .first()
            .map(|value| value_to_string_lossy(rt, value))
            .unwrap_or_default();
        let listener = args.get(1).cloned().unwrap_or(Value::Undefined);
        for slot in [FS_LISTENERS_SLOT, "__cruft_fs_once_listeners"] {
            if let Value::Object(registry) = rt.object_get(this, slot) {
                remove_fs_listener_from_registry(rt, registry, &event, &listener);
            }
        }
        Ok(Value::Object(this))
    });
}

fn value_to_string_lossy(rt: &Runtime, v: &Value) -> String {
    match v {
        Value::String(s) => s.as_str().to_string(),
        _ => rusty_js_runtime::abstract_ops::to_string(v)
            .as_str()
            .to_string(),
    }
}

fn fs_emit(rt: &mut Runtime, obj: ObjectRef, event: &str, args: Vec<Value>) {
    let registry = match rt.object_get(obj, FS_LISTENERS_SLOT) {
        Value::Object(id) => id,
        _ => return,
    };
    if let Value::Object(arr) = rt.object_get(registry, event) {
        let len = rt.array_length(arr);
        for i in 0..len {
            let cb = rt.object_get(arr, &i.to_string());
            if rt.is_callable(&cb) {
                let _ = rt.call_function(cb, Value::Object(obj), args.clone());
            }
        }
    }
    let once_registry = match rt.object_get(obj, "__cruft_fs_once_listeners") {
        Value::Object(registry) => registry,
        _ => return,
    };
    let once = match rt.object_get(once_registry, event) {
        Value::Object(listeners) => listeners,
        _ => return,
    };

    rt.object_set(once_registry, event.into(), Value::Undefined);
    let once_len = rt.array_length(once);
    for i in 0..once_len {
        let cb = rt.object_get(once, &i.to_string());
        if rt.is_callable(&cb) {
            let _ = rt.call_function(cb, Value::Object(obj), args.clone());
        }
    }
}

fn fs_error_object(rt: &mut Runtime, code: &str, message: &str) -> Value {
    fs_error_object_full(rt, code, message, None, None)
}

fn fs_watch_entry_error(rt: &mut Runtime, path: &str) -> RuntimeError {
    let error = fs_error_object_full(
        rt,
        "ENOENT",
        &format!("ENOENT: no such file or directory, watch '{path}'"),
        Some("watch"),
        Some(path),
    );
    if let Value::Object(object) = error.clone() {
        rt.object_set(
            object,
            "filename".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(path))),
        );
    }
    RuntimeError::Thrown(error)
}

fn fs_error_object_full(
    rt: &mut Runtime,
    code: &str,
    message: &str,
    syscall: Option<&str>,
    path: Option<&str>,
) -> Value {
    let js = |s: &str| {
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            s.to_string(),
        )))
    };
    let msg_v = js(message);
    let ctor = rt.global_get("Error");
    let err = match rt.construct(ctor, vec![msg_v.clone()]) {
        Ok(Value::Object(id)) => id,
        _ => {
            let o = new_object(rt);
            rt.object_set(o, "message".into(), msg_v);
            o
        }
    };
    if let Some(errno) = node_errno(code) {
        rt.object_set(err, "errno".into(), Value::Number(f64::from(errno)));
    }
    rt.object_set(err, "code".into(), js(code));
    if let Some(sc) = syscall {
        rt.object_set(err, "syscall".into(), js(sc));
    }
    if let Some(p) = path {
        rt.object_set(err, "path".into(), js(p));
    }
    Value::Object(err)
}

fn fs_fd_operation_error(
    rt: &mut Runtime,
    syscall: &str,
    error: std::io::Error,
) -> Result<RuntimeError, RuntimeError> {
    let code = io_err_code(&error);
    let desc = node_strerror(code)
        .map(str::to_string)
        .unwrap_or_else(|| error.to_string());
    let message = format!("{code}: {desc}, {syscall}");
    let message_value = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message)));
    let err = match rt.construct(rt.global_get("Error"), vec![message_value.clone()]) {
        Ok(Value::Object(err)) => err,
        _ => {
            let err = new_object(rt);
            rt.object_set(err, "message".into(), message_value);
            err
        }
    };
    if let Some(errno) = node_errno(code) {
        rt.object_set_via(err, "errno".into(), Value::Number(f64::from(errno)))?;
    }
    rt.object_set_via(
        err,
        "code".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            code.to_string(),
        ))),
    )?;
    rt.object_set_via(
        err,
        "syscall".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            syscall.to_string(),
        ))),
    )?;
    Ok(RuntimeError::Thrown(Value::Object(err)))
}

fn node_errno(code: &str) -> Option<i32> {
    Some(match code {
        "ENOENT" => -2,
        "EACCES" => -13,
        "EEXIST" => -17,
        "EXDEV" => -18,
        "ENOTDIR" => -20,
        "EISDIR" => -21,
        "ENOTEMPTY" => -39,
        "ENAMETOOLONG" => -36,
        "EPERM" => -1,
        "EIO" => -5,
        "EBADF" => -9,
        "EMFILE" => -24,
        "EFBIG" => -27,
        "ENOSPC" => -28,
        _ => return None,
    })
}

fn node_strerror(code: &str) -> Option<&'static str> {
    Some(match code {
        "ENOENT" => "no such file or directory",
        "EACCES" => "permission denied",
        "EEXIST" => "file already exists",
        "EXDEV" => "cross-device link not permitted",
        "ENOTDIR" => "not a directory",
        "EISDIR" => "illegal operation on a directory",
        "ENOTEMPTY" => "directory not empty",
        "ENAMETOOLONG" => "file name too long",
        "EPERM" => "operation not permitted",
        "EMFILE" => "too many open files",
        "EFBIG" => "file too large",
        "ENOSPC" => "no space left on device",
        _ => return None,
    })
}

fn io_err_code(e: &std::io::Error) -> &'static str {
    use std::io::ErrorKind::*;

    if let Some(errno) = e.raw_os_error() {
        match errno {
            2 => return "ENOENT",
            13 => return "EACCES",
            17 => return "EEXIST",
            18 => return "EXDEV",
            20 => return "ENOTDIR",
            21 => return "EISDIR",
            24 => return "EMFILE",
            39 => return "ENOTEMPTY",
            36 => return "ENAMETOOLONG",
            27 => return "EFBIG",
            28 => return "ENOSPC",
            _ => {}
        }
    }
    match e.kind() {
        NotFound => "ENOENT",
        PermissionDenied => "EACCES",
        AlreadyExists => "EEXIST",
        _ => "EIO",
    }
}

fn realpath_first_missing(path: &str) -> String {
    let mut acc = std::path::PathBuf::new();
    for comp in std::path::Path::new(path).components() {
        acc.push(comp);
        if std::fs::symlink_metadata(&acc).is_err() {
            return acc.to_string_lossy().into_owned();
        }
    }
    path.to_string()
}

fn canonicalize_realpath(path: &str) -> std::io::Result<std::path::PathBuf> {
    match std::fs::canonicalize(path) {
        Ok(path) => Ok(path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let fd_link = std::fs::read_link(path)?;
            let terminal = std::fs::read_link(&fd_link)?;
            if terminal.to_string_lossy().starts_with("pipe:[") {
                Ok(std::path::PathBuf::from(format!(
                    "/proc/{}/fd/{}",
                    std::process::id(),
                    terminal.to_string_lossy()
                )))
            } else {
                Err(error)
            }
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn fs_io_throw(rt: &mut Runtime, syscall: &str, e: std::io::Error) -> RuntimeError {
    let code = io_err_code(&e);
    let desc = node_strerror(code)
        .map(str::to_string)
        .unwrap_or_else(|| e.to_string());
    RuntimeError::Thrown(fs_error_object_full(
        rt,
        code,
        &format!("{code}: {desc}, {syscall}"),
        Some(syscall),
        None,
    ))
}

fn fs_throw(rt: &mut Runtime, syscall: &str, path: &str, e: std::io::Error) -> RuntimeError {
    let code = io_err_code(&e);
    let desc = node_strerror(code)
        .map(str::to_string)
        .unwrap_or_else(|| e.to_string());
    let msg = format!("{code}: {desc}, {syscall} '{path}'");
    RuntimeError::Thrown(fs_error_object_full(
        rt,
        code,
        &msg,
        Some(syscall),
        Some(path),
    ))
}

const FS_READFILE_MAX_BYTES: u64 = (1_u64 << 31) - 1;

fn fs_readfile_metadata_too_large(
    rt: &mut Runtime,
    metadata: &std::fs::Metadata,
) -> Option<RuntimeError> {
    if !metadata.is_file() || metadata.len() <= FS_READFILE_MAX_BYTES {
        return None;
    }
    Some(crate::node_stubs::node_code_error(
        rt,
        "RangeError",
        "ERR_FS_FILE_TOO_LARGE",
        &format!("File size ({}) is greater than 2 GiB", metadata.len()),
    ))
}

fn fs_readfile_too_large(rt: &mut Runtime, path: &str) -> Option<RuntimeError> {
    let metadata = std::fs::metadata(path).ok()?;
    fs_readfile_metadata_too_large(rt, &metadata)
}

fn rm_directory_error(rt: &mut Runtime, path: &str) -> RuntimeError {
    RuntimeError::Thrown(fs_error_object_full(
        rt,
        "ERR_FS_EISDIR",
        &format!("Path is a directory: rm returned EISDIR (is a directory) {path}"),
        Some("rm"),
        Some(path),
    ))
}

fn fs_two_path_throw(
    rt: &mut Runtime,
    syscall: &str,
    path: &str,
    dest: &str,
    e: std::io::Error,
) -> RuntimeError {
    let code = io_err_code(&e);
    let desc = node_strerror(code)
        .map(str::to_string)
        .unwrap_or_else(|| e.to_string());
    let message = format!("{code}: {desc}, {syscall} '{path}' -> '{dest}'");
    let error = fs_error_object_full(rt, code, &message, Some(syscall), Some(path));
    if let Value::Object(id) = error {
        rt.object_set(
            id,
            "dest".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                dest.to_string(),
            ))),
        );
        return RuntimeError::Thrown(Value::Object(id));
    }
    RuntimeError::Thrown(error)
}

fn opt_usize(rt: &Runtime, opts: Option<ObjectRef>, key: &str) -> Option<usize> {
    let o = opts?;
    match rt.object_get(o, key) {
        Value::Number(n) if n >= 0.0 => Some(n as usize),
        _ => None,
    }
}

fn read_stream_option(rt: &mut Runtime, opts: ObjectRef, key: &str) -> Result<Value, RuntimeError> {
    let reflect = match rt.global_get("Reflect") {
        Value::Object(id) => id,
        _ => return Ok(rt.object_get(opts, key)),
    };
    let get = rt.object_get(reflect, "get");
    if !rt.is_callable(&get) {
        return Ok(rt.object_get(opts, key));
    }
    rt.call_function(
        get,
        Value::Object(reflect),
        vec![
            Value::Object(opts),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(key))),
        ],
    )
}

fn opt_string(rt: &Runtime, opts: Option<ObjectRef>, key: &str) -> Option<String> {
    let o = opts?;
    match rt.object_get(o, key) {
        Value::String(s) => Some(s.as_str().to_string()),
        _ => None,
    }
}

fn install_fs_stream_shape(
    rt: &mut Runtime,
    obj: ObjectRef,
    opts_arg: Option<&Value>,
    default_flags: &str,
    proto_global_key: &str,
) -> Result<(), RuntimeError> {
    let opts_obj = match opts_arg {
        Some(Value::Object(o)) => Some(*o),
        _ => None,
    };
    let flags = match opts_obj {
        Some(o) => match read_stream_option(rt, o, "flags")? {
            Value::String(s) => s.as_str().to_string(),
            _ => default_flags.to_string(),
        },
        None => default_flags.to_string(),
    };
    let mode = match opts_obj {
        Some(o) => match read_stream_option(rt, o, "mode")? {
            Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
            _ => 0o666,
        },
        None => 0o666,
    };

    let auto_close = match opts_obj {
        Some(o) => !matches!(
            read_stream_option(rt, o, "autoClose")?,
            Value::Boolean(false)
        ),
        None => true,
    };

    let fd = match opts_obj {
        Some(o) => match read_stream_option(rt, o, "fd")? {
            n @ Value::Number(_) => n,
            _ => Value::Null,
        },
        None => Value::Null,
    };
    rt.object_set(
        obj,
        "flags".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(flags))),
    );
    rt.object_set(obj, "mode".into(), Value::Number(mode as f64));
    rt.object_set(obj, "autoClose".into(), Value::Boolean(auto_close));
    rt.set_engine_sentinel(obj, "__cruft_fs_stream_instance", Value::Boolean(true));
    rt.object_set(obj, "fd".into(), fd);
    rt.object_set(obj, "pending".into(), Value::Boolean(true));
    if default_flags != "r" {
        let high_water_mark = match opts_obj {
            Some(o) => match read_stream_option(rt, o, "highWaterMark")? {
                Value::Number(n) if n.is_finite() && n >= 0.0 => n,
                _ => 16_384.0,
            },
            None => 16_384.0,
        };
        rt.object_set(
            obj,
            "writableHighWaterMark".into(),
            Value::Number(high_water_mark),
        );
        rt.set_engine_sentinel(obj, "__cruft_fs_write_pending", Value::Number(0.0));
        rt.set_engine_sentinel(obj, "__cruft_fs_write_need_drain", Value::Boolean(false));
    }
    if let Value::Object(proto) = rt.global_get(proto_global_key) {

        let class_name = if default_flags == "r" {
            "Readable"
        } else {
            "Writable"
        };
        if let Value::Object(se) = rt.global_get("stream") {
            if let Value::Object(class_ctor) = rt.object_get(se, class_name) {
                if let Value::Object(class_proto) = rt.object_get(class_ctor, "prototype") {
                    if !matches!(rt.obj(proto).proto, Some(p) if p == class_proto) {
                        rt.set_object_prototype_internal(proto, Some(class_proto));
                    }
                }
            }
        }
        rt.set_object_prototype_internal(obj, Some(proto));
    }
    Ok(())
}

fn validate_read_stream_range(
    rt: &mut Runtime,
    opts_arg: Option<&Value>,
) -> Result<(), RuntimeError> {
    let opts = match opts_arg {
        None | Some(Value::Undefined | Value::Null | Value::String(_)) => return Ok(()),
        Some(Value::Object(opts)) => *opts,
        Some(_) => {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"options\" argument must be of type string or an instance of Object",
            ));
        }
    };
    let source_fd = read_stream_option(rt, opts, "fd")?;
    let source_is_file_handle = matches!(
        source_fd,
        Value::Object(id)
            if matches!(rt.object_get(id, "__cruft_file_handle__"), Value::Boolean(true))
    );
    if source_is_file_handle && !matches!(read_stream_option(rt, opts, "fs")?, Value::Undefined) {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "Error",
            "ERR_METHOD_NOT_IMPLEMENTED",
            "The FileHandle with fs method is not implemented",
        ));
    }
    let signal = read_stream_option(rt, opts, "signal")?;
    if !matches!(signal, Value::Undefined)
        && !matches!(signal, Value::Object(id) if matches!(rt.object_get(id, "aborted"), Value::Boolean(_)))
    {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"options.signal\" property must be an AbortSignal",
        ));
    }
    let read_bound = |rt: &mut Runtime, key: &str, allow_infinity: bool| {
        let value = read_stream_option(rt, opts, key)?;
        match value {
            Value::Undefined => Ok(None),
            Value::Number(n) if allow_infinity && n == f64::INFINITY => Ok(None),
            Value::Number(n)
                if n.is_finite()
                    && n >= 0.0
                    && n.fract() == 0.0
                    && n <= 9_007_199_254_740_991.0 =>
            {
                Ok(Some(n as usize))
            }
            Value::Number(_) => Err(crate::node_stubs::node_code_error(
                rt,
                "RangeError",
                "ERR_OUT_OF_RANGE",
                &format!("The value of \"{key}\" is out of range"),
            )),
            _ => Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!("The \"{key}\" property must be of type number"),
            )),
        }
    };
    let start = read_bound(rt, "start", false)?;
    let end = read_bound(rt, "end", true)?;
    if let (Some(start), Some(end)) = (start, end) {
        if start > end {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "RangeError",
                "ERR_OUT_OF_RANGE",
                &format!(
                    "The value of \"start\" is out of range. It must be <= \"end\" (here: {end}). Received {start}"
                ),
            ));
        }
    }
    Ok(())
}

fn validate_stream_windows_handle_options(
    rt: &mut Runtime,
    opts_arg: Option<&Value>,
) -> Result<(), RuntimeError> {
    let Some(Value::Object(options)) = opts_arg else {
        return Ok(());
    };

    let windows_handle = read_stream_option(rt, *options, "windowsHandle")?;
    if !matches!(windows_handle, Value::Undefined) {
        let fd = read_stream_option(rt, *options, "fd")?;
        if !matches!(fd, Value::Undefined) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "Error",
                "ERR_INCOMPATIBLE_OPTION_PAIR",
                "The options.windowsHandle and options.fd properties are mutually exclusive",
            ));
        }
        #[cfg(not(windows))]
        {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "Error",
                "ERR_FEATURE_UNAVAILABLE_ON_PLATFORM",
                "The options.windowsHandle property is only available on Windows",
            ));
        }
    }
    Ok(())
}

fn validate_stream_fs_options(
    rt: &mut Runtime,
    opts_arg: Option<&Value>,
    write: bool,
) -> Result<(), RuntimeError> {
    let Some(Value::Object(options)) = opts_arg else {
        return Ok(());
    };
    validate_stream_windows_handle_options(rt, opts_arg)?;
    let fs_impl = read_stream_option(rt, *options, "fs")?;
    let Value::Object(fs_impl) = fs_impl else {
        if matches!(fs_impl, Value::Undefined) {
            return Ok(());
        }
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            "The \"options.fs\" property must be of type object",
        ));
    };
    let methods: &[&str] = if write {
        &["open", "close", "write"]
    } else {
        &["open", "close", "read"]
    };
    for method in methods {
        let value = read_stream_option(rt, fs_impl, method)?;
        if rt.is_callable(&value) {
            continue;
        }
        let received = rusty_js_runtime::node_received::received_suffix(rt, Some(&(value).clone()));
        return Err(crate::node_stubs::node_code_error(
            rt,
            "TypeError",
            "ERR_INVALID_ARG_TYPE",
            &format!("The \"options.fs.{method}\" property must be of type function.{received}"),
        ));
    }

    if write {
        let writev = read_stream_option(rt, fs_impl, "writev")?;
        if !matches!(writev, Value::Undefined) && !rt.is_callable(&writev) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"options.fs.writev\" property must be of type function",
            ));
        }
    }
    Ok(())
}

fn schedule_read_stream_pump(
    rt: &mut Runtime,
    obj: ObjectRef,
    delay_ms: u64,
) -> Result<(), RuntimeError> {
    let pump = rt.object_get(obj, "__cruft_read_stream_pump");
    let scheduler = if delay_ms == 0 {
        rt.global_get("setImmediate")
    } else {
        rt.global_get("setTimeout")
    };
    if rt.is_callable(&pump) && rt.is_callable(&scheduler) {
        let args = if delay_ms == 0 {
            vec![pump]
        } else {
            vec![pump, Value::Number(delay_ms as f64)]
        };
        rt.call_function(scheduler, Value::Undefined, args)?;
    }
    Ok(())
}

fn finish_read_stream(rt: &mut Runtime, obj: ObjectRef) {
    if matches!(
        rt.object_get(obj, "__cruft_read_stream_closed"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(obj, "__cruft_read_stream_closed", Value::Boolean(true));
    rt.object_set(obj, "destroyed".into(), Value::Boolean(true));
    if let Value::Object(handle) = rt.object_get(obj, "__cruft_read_stream_filehandle_owner") {
        rt.set_engine_sentinel(
            handle,
            "__cruft_filehandle_stream_borrowed",
            Value::Boolean(false),
        );
    }
    if !matches!(
        rt.object_get(obj, "__cruft_read_stream_borrows_filehandle"),
        Value::Boolean(true)
    ) {
        if let Value::Number(fd) = rt.object_get(obj, "fd") {
            let _ = rt.node_fs_fd_remove(fd as i32);
        }
    }
    rt.object_set(obj, "fd".into(), Value::Null);
    if matches!(rt.object_get(obj, "__fs_emit_close"), Value::Boolean(true)) {
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "fs.ReadStream close",
            vec![obj],
            move |rt| {
                fs_emit(rt, obj, "close", Vec::new());
                Ok(())
            },
        );
    }
}

fn make_read_stream(
    rt: &mut Runtime,
    path: String,
    opts_arg: Option<Value>,
) -> Result<ObjectRef, RuntimeError> {

    validate_read_stream_range(rt, opts_arg.as_ref())?;
    validate_stream_fs_options(rt, opts_arg.as_ref(), false)?;
    crate::stream::ensure_installed(rt);
    let obj = new_object(rt);
    install_fs_emitter(rt, obj);
    rt.object_set(
        obj,
        "path".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            path.clone(),
        ))),
    );
    rt.object_set(obj, "bytesRead".into(), Value::Number(0.0));

    rt.object_set(obj, "readableFlowing".into(), Value::Null);
    rt.object_set(obj, "destroyed".into(), Value::Boolean(false));
    install_fs_stream_shape(
        rt,
        obj,
        opts_arg.as_ref(),
        "r",
        "__cruft_fs_readstream_proto",
    )?;
    register_method(rt, obj, "close", |rt, _args| {
        if let Value::Object(t) = rt.current_this() {
            finish_read_stream(rt, t);
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "destroy", |rt, _args| {

        if let Value::Object(t) = rt.current_this() {
            finish_read_stream(rt, t);
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "pause", |rt, _args| {
        if let Value::Object(this) = rt.current_this() {
            rt.object_set(this, "readableFlowing".into(), Value::Boolean(false));
            rt.set_engine_sentinel(this, "__fs_read_paused", Value::Boolean(true));
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "resume", |rt, _args| {
        if let Value::Object(this) = rt.current_this() {
            rt.object_set(this, "readableFlowing".into(), Value::Boolean(true));
            rt.set_engine_sentinel(this, "__fs_read_paused", Value::Boolean(false));
        }
        Ok(rt.current_this())
    });
    register_method(rt, obj, "isPaused", |rt, _args| {
        let paused = match rt.current_this() {
            Value::Object(this) => matches!(
                rt.object_get(this, "__fs_read_paused"),
                Value::Boolean(true)
            ),
            _ => false,
        };
        Ok(Value::Boolean(paused))
    });

    register_method(rt, obj, "pipe", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            _ => return Ok(Value::Undefined),
        };
        let dest = match args.first() {
            Some(Value::Object(d)) => *d,
            _ => return Ok(rt.current_this()),
        };
        let sval = |s: &str| Value::String(Rc::new(rusty_js_runtime::value::JsString::from(s)));
        let on = rt.object_get(this, "on");
        if !rt.is_callable(&on) {
            return Ok(Value::Object(dest));
        }

        let end_dest = !matches!(
            args.get(1),
            Some(Value::Object(options))
                if matches!(rt.object_get(*options, "end"), Value::Boolean(false))
        );
        let edge = new_object(rt);
        let on_data = make_callable_rooted(rt, "pipe.onData", vec![dest], move |rt, a| {
            let chunk = a.first().cloned().unwrap_or(Value::Undefined);
            let w = rt.object_get(dest, "write");
            if rt.is_callable(&w) {
                crate::host_callback::deliver_user_callback(
                    rt,
                    w,
                    Value::Object(dest),
                    vec![chunk],
                    None,
                )?;
            }
            Ok(Value::Undefined)
        });
        let on_end = make_callable_rooted(rt, "pipe.onEnd", vec![dest], move |rt, _a| {
            if end_dest {
                let e = rt.object_get(dest, "end");
                if rt.is_callable(&e) {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        e,
                        Value::Object(dest),
                        Vec::new(),
                        None,
                    )?;
                }
            }
            Ok(Value::Undefined)
        });
        let on_err = make_callable_rooted(rt, "pipe.onError", vec![dest], move |rt, a| {
            let err = a.first().cloned().unwrap_or(Value::Undefined);
            let em = rt.object_get(dest, "emit");
            if rt.is_callable(&em) {
                let etag = Value::String(Rc::new(rusty_js_runtime::value::JsString::from("error")));
                crate::host_callback::deliver_user_callback(
                    rt,
                    em,
                    Value::Object(dest),
                    vec![etag, err],
                    None,
                )?;
            }
            Ok(Value::Undefined)
        });
        let unpipe =
            make_callable_rooted(rt, "pipe.unpipe", vec![this, dest, edge], move |rt, _a| {
                if matches!(rt.object_get(edge, "done"), Value::Boolean(true)) {
                    return Ok(Value::Undefined);
                }
                rt.object_set(edge, "done".into(), Value::Boolean(true));
                let remove = rt.object_get(this, "removeListener");
                if rt.is_callable(&remove) {
                    for (event, key) in
                        [("data", "on_data"), ("end", "on_end"), ("error", "on_err")]
                    {
                        let listener = rt.object_get(edge, key);
                        let _ = rt.call_function(
                            remove.clone(),
                            Value::Object(this),
                            vec![
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    event,
                                ))),
                                listener,
                            ],
                        );
                    }
                }
                let remove_dest = rt.object_get(dest, "removeListener");
                if rt.is_callable(&remove_dest) {
                    let listener = rt.object_get(edge, "unpipe");
                    for event in ["finish", "close"] {
                        let _ = rt.call_function(
                            remove_dest.clone(),
                            Value::Object(dest),
                            vec![
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    event,
                                ))),
                                listener.clone(),
                            ],
                        );
                    }
                }
                let emit = rt.object_get(dest, "emit");
                if rt.is_callable(&emit) {
                    let _ = rt.call_function(
                        emit,
                        Value::Object(dest),
                        vec![
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                "unpipe",
                            ))),
                            Value::Object(this),
                        ],
                    );
                }
                Ok(Value::Undefined)
            });
        for (key, value) in [
            ("on_data", on_data),
            ("on_end", on_end),
            ("on_err", on_err),
            ("unpipe", unpipe),
        ] {
            rt.object_set(edge, key.into(), Value::Object(value));
        }
        let _ = rt.call_function(
            on.clone(),
            Value::Object(this),
            vec![sval("end"), Value::Object(on_end)],
        );
        let _ = rt.call_function(
            on.clone(),
            Value::Object(this),
            vec![sval("data"), Value::Object(on_data)],
        );
        let _ = rt.call_function(
            on,
            Value::Object(this),
            vec![sval("error"), Value::Object(on_err)],
        );
        let dest_once = rt.object_get(dest, "once");
        if rt.is_callable(&dest_once) {
            for event in ["finish", "close"] {
                let _ = rt.call_function(
                    dest_once.clone(),
                    Value::Object(dest),
                    vec![sval(event), Value::Object(unpipe)],
                );
            }
        }
        let emit = rt.object_get(dest, "emit");
        if rt.is_callable(&emit) {
            let _ = rt.call_function(
                emit,
                Value::Object(dest),
                vec![sval("pipe"), Value::Object(this)],
            );
        }
        Ok(Value::Object(dest))
    });

    let (encoding, start, end, hwm, emit_close) = match &opts_arg {
        Some(Value::String(s)) => (Some(s.as_str().to_string()), None, None, 65536usize, true),
        Some(Value::Object(o)) => {
            let encoding = match read_stream_option(rt, *o, "encoding")? {
                Value::String(s) => Some(s.as_str().to_string()),
                _ => None,
            };
            let start = match read_stream_option(rt, *o, "start")? {
                Value::Number(n) if n >= 0.0 => Some(n as usize),
                _ => None,
            };
            let end = match read_stream_option(rt, *o, "end")? {
                Value::Number(n) if n >= 0.0 => Some(n as usize),
                _ => None,
            };
            let hwm = match read_stream_option(rt, *o, "highWaterMark")? {
                Value::Number(n) if n >= 0.0 => n as usize,
                _ => 65536,
            };
            let emit_close = !matches!(
                read_stream_option(rt, *o, "emitClose")?,
                Value::Boolean(false)
            );
            (encoding, start, end, hwm, emit_close)
        }
        _ => (None, None, None, 65536usize, true),
    };
    let hwm = hwm.max(1);
    rt.set_engine_sentinel(obj, "__fs_emit_close", Value::Boolean(emit_close));
    let mut borrows_filehandle = false;
    let source_fd = match opts_arg.as_ref() {
        Some(Value::Object(o)) => match read_stream_option(rt, *o, "fd")? {
            Value::Number(n) if n.is_finite() && n.fract() == 0.0 && n >= 0.0 => Some(n as i32),
            Value::Object(handle)
                if matches!(
                    rt.object_get(handle, "__cruft_file_handle__"),
                    Value::Boolean(true)
                ) =>
            {
                match rt.object_get(handle, "__cruft_fd") {
                    Value::Number(n) if n.is_finite() && n.fract() == 0.0 && n >= 0.0 => {

                        borrows_filehandle = true;
                        Some(n as i32)
                    }
                    _ => None,
                }
            }
            _ => None,
        },
        _ => None,
    };
    if source_fd.is_some() {

        rt.object_set(obj, "path".into(), Value::Undefined);
    }
    if borrows_filehandle {
        rt.set_engine_sentinel(
            obj,
            "__cruft_read_stream_borrows_filehandle",
            Value::Boolean(true),
        );
        if let Some(Value::Object(options)) = opts_arg.as_ref() {
            if let Value::Object(handle) = read_stream_option(rt, *options, "fd")? {
                rt.set_engine_sentinel(
                    handle,
                    "__cruft_filehandle_stream_borrowed",
                    Value::Boolean(true),
                );
                rt.set_engine_sentinel(
                    obj,
                    "__cruft_read_stream_filehandle_owner",
                    Value::Object(handle),
                );
            }
        }
    }
    if let Some(start) = start {
        rt.object_set(obj, "start".into(), Value::Number(start as f64));
    }
    if let Some(end) = end {
        rt.object_set(obj, "end".into(), Value::Number(end as f64));
    }

    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "fs.createReadStream open",
        vec![obj],
        move |rt| {

            if matches!(rt.object_get(obj, "__fs_read_paused"), Value::Boolean(true)) {
                return Ok(());
            }

            rt.object_set(obj, "pending".into(), Value::Boolean(false));
            let stream_fd = if let Some(fd) = source_fd {
                Ok(fd)
            } else {
                std::fs::File::open(&path).map(|file| rt.node_fs_fd_insert(file).0)
            };
            let stream_fd = match stream_fd {
                Ok(fd) => {
                    rt.object_set(obj, "fd".into(), Value::Number(fd as f64));
                    fs_emit(rt, obj, "open", vec![Value::Number(fd as f64)]);
                    Ok(fd)
                }
                Err(e) => Err(e),
            };
            match stream_fd {
                Err(e) => {
                    let code = io_err_code(&e);
                    let desc = node_strerror(code)
                        .map(str::to_string)
                        .unwrap_or_else(|| e.to_string());
                    let err = fs_error_object_full(
                        rt,
                        code,
                        &format!("{code}: {desc}, open '{path}'"),
                        Some("open"),
                        Some(&path),
                    );
                    fs_emit(rt, obj, "error", vec![err]);
                    if matches!(rt.object_get(obj, "autoClose"), Value::Boolean(true)) {
                        finish_read_stream(rt, obj);
                    }
                }
                Ok(stream_fd) => {
                    let offset = start.unwrap_or(0);
                    rt.set_engine_sentinel(
                        obj,
                        "__cruft_read_stream_offset",
                        Value::Number(offset as f64),
                    );
                    let pump = make_callable_rooted(
                        rt,
                        "fs.ReadStream pump",
                        vec![obj],
                        move |rt, _args| {
                            if matches!(rt.object_get(obj, "destroyed"), Value::Boolean(true)) {
                                return Ok(Value::Undefined);
                            }
                            let offset = match rt.object_get(obj, "__cruft_read_stream_offset") {
                                Value::Number(n) if n.is_finite() && n >= 0.0 => n as usize,
                                _ => 0,
                            };
                            let max_len = end
                                .map(|last| last.saturating_add(1).saturating_sub(offset))
                                .unwrap_or(hwm)
                                .min(hwm);
                            let mut bytes = vec![0; max_len];
                            let read = if max_len == 0 {
                                Ok(0)
                            } else {
                                use std::io::{Read, Seek, SeekFrom};
                                match rt.node_fs_fd_get_mut(stream_fd) {
                                    Some(file) => {
                                        let mut file = file.lock().unwrap();
                                        file.seek(SeekFrom::Start(offset as u64))
                                            .and_then(|_| file.read(&mut bytes))
                                    }
                                    None => Err(std::io::Error::from(std::io::ErrorKind::NotFound)),
                                }
                            };
                            match read {
                                Ok(0) => {
                                    fs_emit(rt, obj, "end", Vec::new());
                                    if matches!(
                                        rt.object_get(obj, "autoClose"),
                                        Value::Boolean(true)
                                    ) {
                                        finish_read_stream(rt, obj);
                                    }
                                }
                                Ok(read) => {
                                    bytes.truncate(read);
                                    let next = offset.saturating_add(read);
                                    rt.set_engine_sentinel(
                                        obj,
                                        "__cruft_read_stream_offset",
                                        Value::Number(next as f64),
                                    );
                                    let initial = start.unwrap_or(0);
                                    rt.object_set(
                                        obj,
                                        "bytesRead".into(),
                                        Value::Number(next.saturating_sub(initial) as f64),
                                    );
                                    let chunk = match &encoding {
                                        Some(enc) if matches!(enc.as_str(), "utf8" | "utf-8") => {
                                            Value::String(Rc::new(
                                                rusty_js_runtime::value::JsString::from(
                                                    String::from_utf8_lossy(&bytes).into_owned(),
                                                ),
                                            ))
                                        }
                                        _ => fs_buffer_from_bytes(rt, &bytes),
                                    };
                                    fs_emit(rt, obj, "data", vec![chunk]);
                                    if !matches!(
                                        rt.object_get(obj, "destroyed"),
                                        Value::Boolean(true)
                                    ) {

                                        schedule_read_stream_pump(
                                            rt,
                                            obj,
                                            if read < hwm { 1 } else { 0 },
                                        )?;
                                    }
                                }
                                Err(e) => {
                                    let code = io_err_code(&e);
                                    let err = fs_error_object_full(
                                        rt,
                                        code,
                                        &format!("{code}: {}, read '{path}'", e),
                                        Some("read"),
                                        Some(&path),
                                    );
                                    fs_emit(rt, obj, "error", vec![err]);
                                    finish_read_stream(rt, obj);
                                }
                            }
                            Ok(Value::Undefined)
                        },
                    );
                    rt.set_engine_sentinel(obj, "__cruft_read_stream_pump", Value::Object(pump));
                    schedule_read_stream_pump(rt, obj, 0)?;
                }
            }
            Ok(())
        },
    );

    crate::stream::install_async_iterator(rt, obj);
    Ok(obj)
}

fn make_write_stream_with_adapter_validation(
    rt: &mut Runtime,
    path: Option<String>,
    opts_arg: Option<Value>,
    validate_adapter: bool,
) -> Result<ObjectRef, RuntimeError> {

    validate_read_stream_range(rt, opts_arg.as_ref())?;
    if validate_adapter {
        validate_stream_fs_options(rt, opts_arg.as_ref(), true)?;
    }
    crate::stream::ensure_installed(rt);
    let obj = new_object(rt);
    install_fs_emitter(rt, obj);
    rt.object_set(
        obj,
        "path".into(),
        match &path {
            Some(path) => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                path.clone(),
            ))),
            None => Value::Undefined,
        },
    );
    rt.object_set(obj, "bytesWritten".into(), Value::Number(0.0));
    rt.object_set(obj, "closed".into(), Value::Boolean(false));
    install_fs_stream_shape(
        rt,
        obj,
        opts_arg.as_ref(),
        "w",
        "__cruft_fs_writestream_proto",
    )?;

    let mut adapter = None;
    if validate_adapter {
        if let Some(Value::Object(options)) = opts_arg.as_ref() {
            if let Value::Object(a) = read_stream_option(rt, *options, "fs")? {
                if matches!(read_stream_option(rt, *options, "fd")?, Value::Undefined) {
                    adapter = Some(a);
                }
            }
        }
    }

    let (encoding, flags, emit_close) = match &opts_arg {
        Some(Value::String(s)) => (Some(s.as_str().to_string()), "w".to_string(), true),
        Some(Value::Object(o)) => (
            opt_string(rt, Some(*o), "encoding"),
            opt_string(rt, Some(*o), "flags").unwrap_or_else(|| "w".to_string()),
            !matches!(rt.object_get(*o, "emitClose"), Value::Boolean(false)),
        ),
        _ => (None, "w".to_string(), true),
    };
    if let (Some(adapter), Some(path)) = (adapter, path.as_ref()) {
        return make_adapter_write_stream(rt, obj, adapter, path, &flags, encoding, emit_close);
    }

    let mut source_handle = None;
    let supplied_fd = match opts_arg.as_ref() {
        Some(Value::Object(o)) => match read_stream_option(rt, *o, "fd")? {
            Value::Number(n) if n.is_finite() && n.fract() == 0.0 && n >= 0.0 => Some(n as i32),
            Value::Object(handle)
                if matches!(
                    rt.object_get(handle, "__cruft_file_handle__"),
                    Value::Boolean(true)
                ) && !matches!(
                    rt.object_get(handle, "__cruft_filehandle_closed"),
                    Value::Boolean(true)
                ) =>
            {
                match rt.object_get(handle, "__cruft_fd") {
                    Value::Number(n) if n.is_finite() && n.fract() == 0.0 && n >= 0.0 => {
                        source_handle = Some(handle);
                        Some(n as i32)
                    }
                    _ => None,
                }
            }
            _ => None,
        },
        _ => None,
    };
    let stream_fd = if let Some(fd) = supplied_fd {
        if !rt.node_fs_fd_contains(fd) {
            return Err(RuntimeError::Thrown(fs_error_object_full(
                rt,
                "EBADF",
                "EBADF: bad file descriptor, open",
                Some("open"),
                None,
            )));
        }
        fd
    } else {
        let path = path.as_deref().ok_or_else(|| {
            crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"path\" argument must be of type string or an instance of Buffer or URL",
            )
        })?;
        let mut open = std::fs::OpenOptions::new();
        open.write(true).create(true);
        if flags.starts_with('a') {
            open.append(true);
        } else {
            open.truncate(true);
        }
        let file = open.open(path).map_err(|e| fs_throw(rt, "open", path, e))?;
        rt.node_fs_fd_insert(file).0
    };
    rt.object_set(obj, "fd".into(), Value::Number(stream_fd as f64));
    let auto_close = matches!(rt.object_get(obj, "autoClose"), Value::Boolean(true));

    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "fs.createWriteStream open",
        {
            let mut roots = vec![obj];
            if let Some(handle) = source_handle {
                roots.push(handle);
            }
            roots
        },
        move |rt| {

            rt.object_set(obj, "pending".into(), Value::Boolean(false));
            fs_emit(rt, obj, "open", vec![Value::Number(stream_fd as f64)]);
            Ok(())
        },
    );

    let write_enc = encoding.clone();
    register_method(rt, obj, "write", move |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Boolean(false)),
        };

        let cb = args.iter().rev().find(|a| rt.is_callable(a)).cloned();
        match args.first() {
            Some(Value::String(_)) => {}
            Some(Value::Object(id)) if rt.typed_array_view_bytes(*id).is_some() => {}
            Some(v) if !rt.is_callable(v) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"chunk\" argument must be of type string or an instance of Buffer, TypedArray, or DataView",
                ));
            }
            _ => {}
        }
        let bytes = match args.first() {
            Some(v) if !rt.is_callable(v) => value_to_bytes(rt, v, write_enc.as_deref()),
            _ => Vec::new(),
        };
        let active_fd = match rt.object_get(this, "fd") {
            Value::Number(fd) => fd as i32,
            _ => stream_fd,
        };
        let appended = match rt.node_fs_fd_get_mut(active_fd) {
            Some(file) => {
                std::io::Write::write_all(&mut *file.lock().unwrap(), &bytes).map(|_| bytes.len())
            }
            None => Err(std::io::Error::from(std::io::ErrorKind::NotFound)),
        };
        if let Ok(n) = appended {
            let prior = match rt.object_get(this, "bytesWritten") {
                Value::Number(n) => n,
                _ => 0.0,
            };
            rt.object_set(this, "bytesWritten".into(), Value::Number(prior + n as f64));
        }
        let chunk_len = bytes.len() as f64;
        let pending = match rt.object_get(this, "__cruft_fs_write_pending") {
            Value::Number(n) if n.is_finite() && n >= 0.0 => n,
            _ => 0.0,
        } + chunk_len;
        rt.set_engine_sentinel(this, "__cruft_fs_write_pending", Value::Number(pending));
        let high_water_mark = match rt.object_get(this, "writableHighWaterMark") {
            Value::Number(n) if n.is_finite() && n >= 0.0 => n,
            _ => 16_384.0,
        };
        let backpressured = pending >= high_water_mark;
        if backpressured {
            rt.set_engine_sentinel(this, "__cruft_fs_write_need_drain", Value::Boolean(true));
        }
        let mut completion_roots = vec![this];
        if let Some(Value::Object(c)) = &cb {
            completion_roots.push(*c);
        }
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "fs.WriteStream write completion",
            completion_roots,
            move |rt| {
                let pending = match rt.object_get(this, "__cruft_fs_write_pending") {
                    Value::Number(n) if n.is_finite() && n >= 0.0 => n,
                    _ => 0.0,
                };
                let pending = (pending - chunk_len).max(0.0);
                rt.set_engine_sentinel(this, "__cruft_fs_write_pending", Value::Number(pending));
                let hwm = match rt.object_get(this, "writableHighWaterMark") {
                    Value::Number(n) if n.is_finite() && n >= 0.0 => n,
                    _ => 16_384.0,
                };
                if matches!(
                    rt.object_get(this, "__cruft_fs_write_need_drain"),
                    Value::Boolean(true)
                ) && pending < hwm
                {
                    rt.set_engine_sentinel(
                        this,
                        "__cruft_fs_write_need_drain",
                        Value::Boolean(false),
                    );
                    fs_emit(rt, this, "drain", Vec::new());
                }
                if let Some(c) = &cb {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        c.clone(),
                        Value::Object(this),
                        Vec::new(),
                        None,
                    )?;
                }
                Ok(())
            },
        );

        Ok(Value::Boolean(!backpressured))
    });

    let end_enc = encoding.clone();
    register_method(rt, obj, "end", move |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };

        let cb = args.iter().rev().find(|a| rt.is_callable(a)).cloned();
        if let Some(v) = args.first() {
            if !rt.is_callable(v) {
                let bytes = value_to_bytes(rt, v, end_enc.as_deref());
                let n = bytes.len();
                let active_fd = match rt.object_get(this, "fd") {
                    Value::Number(fd) => fd as i32,
                    _ => stream_fd,
                };
                let wrote = match rt.node_fs_fd_get_mut(active_fd) {
                    Some(file) => std::io::Write::write_all(&mut *file.lock().unwrap(), &bytes),
                    None => Err(std::io::Error::from(std::io::ErrorKind::NotFound)),
                };

                if wrote.is_ok() {
                    let prior = match rt.object_get(this, "bytesWritten") {
                        Value::Number(p) => p,
                        _ => 0.0,
                    };
                    rt.object_set(this, "bytesWritten".into(), Value::Number(prior + n as f64));
                }
            }
        }
        let mut roots = vec![this];
        if let Some(Value::Object(c)) = &cb {
            roots.push(*c);
        }
        if let Some(handle) = source_handle {
            roots.push(handle);
        }
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "fs.WriteStream finish",
            roots,
            move |rt| {
                rt.object_set(this, "writableFinished".into(), Value::Boolean(true));
                fs_emit(rt, this, "finish", Vec::new());

                if let Some(c) = &cb {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        c.clone(),
                        Value::Object(this),
                        Vec::new(),
                        None,
                    )?;
                }
                if auto_close {
                    if let Value::Number(fd) = rt.object_get(this, "fd") {
                        let _ = rt.node_fs_fd_remove(fd as i32);
                    }
                    rt.object_set(this, "fd".into(), Value::Null);
                    rt.object_set(this, "closed".into(), Value::Boolean(true));
                    if let Some(handle) = source_handle {
                        rt.object_set(handle, "fd".into(), Value::Number(-1.0));
                        rt.object_set(handle, "__cruft_fd".into(), Value::Number(-1.0));
                        rt.set_engine_sentinel(
                            handle,
                            "__cruft_filehandle_closed",
                            Value::Boolean(true),
                        );
                        fs_emit(rt, handle, "close", Vec::new());
                    }
                }
                if emit_close && auto_close {
                    fs_emit(rt, this, "close", Vec::new());
                }
                Ok(())
            },
        );
        Ok(Value::Undefined)
    });
    register_method(rt, obj, "close", |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let callback = args.first().filter(|value| rt.is_callable(value)).cloned();
        let first_close = !matches!(
            rt.object_get(this, "__cruft_writestream_close_started"),
            Value::Boolean(true)
        );
        if first_close {
            rt.set_engine_sentinel(
                this,
                "__cruft_writestream_close_started",
                Value::Boolean(true),
            );
        }
        let mut roots = vec![this];
        if let Some(Value::Object(callback)) = &callback {
            roots.push(*callback);
        }
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "fs.WriteStream close",
            roots,
            move |rt| {
                if first_close {
                    rt.set_engine_sentinel(
                        this,
                        "__cruft_writestream_close_emitted",
                        Value::Boolean(true),
                    );
                    if let Value::Number(fd) = rt.object_get(this, "fd") {
                        let _ = rt.node_fs_fd_remove(fd as i32);
                    }
                    rt.object_set(this, "fd".into(), Value::Null);
                    rt.object_set(this, "closed".into(), Value::Boolean(true));
                    fs_emit(rt, this, "close", Vec::new());
                }
                if let Some(callback) = callback {
                    crate::host_callback::deliver_user_callback(
                        rt,
                        callback,
                        Value::Object(this),
                        Vec::new(),
                        None,
                    )?;
                }
                Ok(())
            },
        );
        Ok(Value::Undefined)
    });
    register_method(rt, obj, "destroy", |rt, _args| Ok(rt.current_this()));
    Ok(obj)
}

struct FsAdapterWriteState {
    fd: Option<f64>,
    busy: bool,
    head: u32,
    tail: u32,
    off: f64,
    ending: bool,
    done: bool,
    emit_close: bool,
}

fn fsa_slot(kind: &str, i: u32) -> String {
    format!("__cruft_fsa_{kind}_{i}")
}

fn fsa_err_code(rt: &Runtime, err: &Value) -> Option<String> {
    match err {
        Value::Object(e) => match rt.object_get(*e, "code") {
            Value::String(s) => Some(s.as_str().to_string()),
            _ => Some(String::new()),
        },
        Value::Undefined | Value::Null => None,
        _ => Some(String::new()),
    }
}

fn make_adapter_write_stream(
    rt: &mut Runtime,
    obj: ObjectRef,
    adapter: ObjectRef,
    path: &str,
    flags: &str,
    encoding: Option<String>,
    emit_close: bool,
) -> Result<ObjectRef, RuntimeError> {
    rt.set_engine_sentinel(
        obj,
        "__cruft_fs_writestream_adapter",
        Value::Object(adapter),
    );
    rt.object_set(obj, "fd".into(), Value::Null);
    let st = Rc::new(RefCell::new(FsAdapterWriteState {
        fd: None,
        busy: false,
        head: 0,
        tail: 0,
        off: 0.0,
        ending: false,
        done: false,
        emit_close,
    }));

    let open_st = st.clone();
    let on_open = make_callable_rooted(rt, "", vec![obj, adapter], move |rt, args| {
        let err = args.first().cloned().unwrap_or(Value::Undefined);
        if fsa_err_code(rt, &err).is_some() {
            fsa_fail(rt, obj, adapter, &open_st, err);
            return Ok(Value::Undefined);
        }
        let fd = match args.get(1) {
            Some(Value::Number(n)) => *n,
            _ => -1.0,
        };
        open_st.borrow_mut().fd = Some(fd);
        rt.object_set(obj, "fd".into(), Value::Number(fd));
        rt.object_set(obj, "pending".into(), Value::Boolean(false));
        fs_emit(rt, obj, "open", vec![Value::Number(fd)]);
        fs_emit(rt, obj, "ready", Vec::new());
        fsa_pump(rt, obj, adapter, &open_st)?;
        Ok(Value::Undefined)
    });
    let open_fn = rt.object_get(adapter, "open");
    let path_v = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
        path.to_string(),
    )));
    let flags_v = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
        flags.to_string(),
    )));
    rt.call_function(
        open_fn,
        Value::Object(adapter),
        vec![
            path_v,
            flags_v,
            Value::Number(0o666 as f64),
            Value::Object(on_open),
        ],
    )?;

    let write_enc = encoding.clone();
    let write_st = st.clone();
    register_method(rt, obj, "write", move |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Boolean(false));
        };
        let cb = args.iter().rev().find(|a| rt.is_callable(a)).cloned();
        let bytes = match args.first() {
            Some(v) if !rt.is_callable(v) => value_to_bytes(rt, v, write_enc.as_deref()),
            _ => Vec::new(),
        };
        fsa_enqueue(rt, this, &write_st, bytes, cb);
        fsa_pump(rt, this, adapter, &write_st)?;
        Ok(Value::Boolean(true))
    });

    let end_st = st.clone();
    register_method(rt, obj, "end", move |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let cb = args.iter().rev().find(|a| rt.is_callable(a)).cloned();
        if let Some(v) = args.first() {
            if !rt.is_callable(v) {
                let bytes = value_to_bytes(rt, v, encoding.as_deref());
                fsa_enqueue(rt, this, &end_st, bytes, None);
            }
        }
        if let Some(cb) = cb {
            rt.set_engine_sentinel(this, "__cruft_fsa_end_cb", cb);
        }
        end_st.borrow_mut().ending = true;
        fsa_pump(rt, this, adapter, &end_st)?;
        Ok(Value::Undefined)
    });

    let close_st = st.clone();
    register_method(rt, obj, "close", move |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if let Some(cb) = args.first().filter(|v| rt.is_callable(v)).cloned() {
            rt.set_engine_sentinel(this, "__cruft_fsa_close_cb", cb);
        }
        if !close_st.borrow().done {
            close_st.borrow_mut().done = true;
            fsa_close(rt, this, adapter, &close_st);
        }
        Ok(Value::Undefined)
    });
    register_method(rt, obj, "destroy", |rt, _args| Ok(rt.current_this()));
    crate::stream::install_async_iterator(rt, obj);
    Ok(obj)
}

fn fsa_enqueue(
    rt: &mut Runtime,
    obj: ObjectRef,
    st: &Rc<RefCell<FsAdapterWriteState>>,
    bytes: Vec<u8>,
    cb: Option<Value>,
) {
    let len = bytes.len();
    let buf = fs_buffer_from_bytes(rt, &bytes);
    let i = st.borrow().tail;
    rt.set_engine_sentinel(obj, &fsa_slot("buf", i), buf);
    rt.set_engine_sentinel(obj, &fsa_slot("len", i), Value::Number(len as f64));
    rt.set_engine_sentinel(obj, &fsa_slot("cb", i), cb.unwrap_or(Value::Undefined));
    st.borrow_mut().tail = i + 1;
}

fn fsa_pump(
    rt: &mut Runtime,
    obj: ObjectRef,
    adapter: ObjectRef,
    st: &Rc<RefCell<FsAdapterWriteState>>,
) -> Result<(), RuntimeError> {
    let (ready, has_chunk, ending) = {
        let s = st.borrow();
        (
            !s.done && !s.busy && s.fd.is_some(),
            s.head < s.tail,
            s.ending,
        )
    };
    if !ready {
        return Ok(());
    }
    if has_chunk {
        st.borrow_mut().busy = true;
        fsa_write_once(rt, obj, adapter, st)?;
        return Ok(());
    }
    if !ending {
        return Ok(());
    }
    st.borrow_mut().done = true;
    rt.object_set(obj, "writableFinished".into(), Value::Boolean(true));
    fs_emit(rt, obj, "finish", Vec::new());
    let end_cb = rt.object_get(obj, "__cruft_fsa_end_cb");
    if rt.is_callable(&end_cb) {
        crate::host_callback::deliver_user_callback(
            rt,
            end_cb,
            Value::Object(obj),
            Vec::new(),
            None,
        )?;
    }
    if matches!(rt.object_get(obj, "autoClose"), Value::Boolean(true)) {
        fsa_close(rt, obj, adapter, st);
    }
    Ok(())
}

fn fsa_write_once(
    rt: &mut Runtime,
    obj: ObjectRef,
    adapter: ObjectRef,
    st: &Rc<RefCell<FsAdapterWriteState>>,
) -> Result<(), RuntimeError> {
    let (i, off, fd) = {
        let s = st.borrow();
        (s.head, s.off, s.fd.unwrap_or(-1.0))
    };
    let buf = rt.object_get(obj, &fsa_slot("buf", i));
    let len = match rt.object_get(obj, &fsa_slot("len", i)) {
        Value::Number(n) => n,
        _ => 0.0,
    };
    let wst = st.clone();
    let on_write = make_callable_rooted(rt, "", vec![obj, adapter], move |rt, args| {
        let err = args.first().cloned().unwrap_or(Value::Undefined);
        match fsa_err_code(rt, &err) {
            Some(code) if code == "EAGAIN" => {

                fsa_write_once(rt, obj, adapter, &wst);
                return Ok(Value::Undefined);
            }
            Some(_) => {
                fsa_fail(rt, obj, adapter, &wst, err);
                return Ok(Value::Undefined);
            }
            None => {}
        }
        let n = match args.get(1) {
            Some(Value::Number(n)) if *n > 0.0 => *n,
            _ => 0.0,
        };
        let prior = match rt.object_get(obj, "bytesWritten") {
            Value::Number(p) => p,
            _ => 0.0,
        };
        rt.object_set(obj, "bytesWritten".into(), Value::Number(prior + n));
        let off = wst.borrow().off + n;
        if off < len && n > 0.0 {
            wst.borrow_mut().off = off;
            fsa_write_once(rt, obj, adapter, &wst)?;
            return Ok(Value::Undefined);
        }
        let cb = rt.object_get(obj, &fsa_slot("cb", i));
        for k in ["buf", "len", "cb"] {
            rt.set_engine_sentinel(obj, &fsa_slot(k, i), Value::Undefined);
        }
        {
            let mut s = wst.borrow_mut();
            s.off = 0.0;
            s.head = i + 1;
            s.busy = false;
        }
        if rt.is_callable(&cb) {
            crate::host_callback::deliver_user_callback(
                rt,
                cb,
                Value::Object(obj),
                Vec::new(),
                None,
            )?;
        }
        fsa_pump(rt, obj, adapter, &wst).map(|_| Value::Undefined)
    });
    let write_fn = rt.object_get(adapter, "write");
    let r = rt.call_function(
        write_fn,
        Value::Object(adapter),
        vec![
            Value::Number(fd),
            buf,
            Value::Number(off),
            Value::Number(len - off),
            Value::Null,
            Value::Object(on_write),
        ],
    );
    if let Err(RuntimeError::Thrown(e)) = r {
        fsa_fail(rt, obj, adapter, st, e);
    }
    Ok(())
}

fn fsa_fail(
    rt: &mut Runtime,
    obj: ObjectRef,
    adapter: ObjectRef,
    st: &Rc<RefCell<FsAdapterWriteState>>,
    err: Value,
) {
    if st.borrow().done && st.borrow().fd.is_none() {
        return;
    }
    st.borrow_mut().done = true;
    rt.object_set(obj, "destroyed".into(), Value::Boolean(true));
    fs_emit(rt, obj, "error", vec![err]);
    fsa_close(rt, obj, adapter, st);
}

fn fsa_close(
    rt: &mut Runtime,
    obj: ObjectRef,
    adapter: ObjectRef,
    st: &Rc<RefCell<FsAdapterWriteState>>,
) {
    let fd = st.borrow_mut().fd.take();
    let emit_close = st.borrow().emit_close;
    let on_close = make_callable_rooted(rt, "", vec![obj], move |rt, _args| {
        rt.object_set(obj, "fd".into(), Value::Null);
        rt.object_set(obj, "closed".into(), Value::Boolean(true));
        if emit_close {
            fs_emit(rt, obj, "close", Vec::new());
        }
        let cb = rt.object_get(obj, "__cruft_fsa_close_cb");
        if rt.is_callable(&cb) {
            crate::host_callback::deliver_user_callback(
                rt,
                cb,
                Value::Object(obj),
                Vec::new(),
                None,
            )?;
        }
        Ok(Value::Undefined)
    });
    match fd {
        Some(fd) => {
            let close_fn = rt.object_get(adapter, "close");
            let r = rt.call_function(
                close_fn,
                Value::Object(adapter),
                vec![Value::Number(fd), Value::Object(on_close)],
            );
            if let Err(RuntimeError::Thrown(e)) = r {
                fs_emit(rt, obj, "error", vec![e]);
            }
        }
        None => {
            let _ = rt.call_function(Value::Object(on_close), Value::Undefined, Vec::new());
        }
    }
}
fn make_write_stream(
    rt: &mut Runtime,
    path: Option<String>,
    opts_arg: Option<Value>,
) -> Result<ObjectRef, RuntimeError> {
    make_write_stream_with_adapter_validation(rt, path, opts_arg, true)
}

fn make_utf8_stream(rt: &mut Runtime, opts_arg: Option<Value>) -> Result<ObjectRef, RuntimeError> {
    let opts = match opts_arg {
        Some(Value::Object(opts)) => opts,
        _ => {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"options\" argument must be an object",
            ))
        }
    };
    let dest = read_stream_option(rt, opts, "dest")?;
    let fd = read_stream_option(rt, opts, "fd")?;
    let path = match dest {
        Value::String(path) => Some(path.as_str().to_string()),
        Value::Undefined | Value::Null if matches!(fd, Value::Number(n) if n.is_finite() && n.fract() == 0.0 && n >= 0.0) => {
            None
        }
        _ => {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"dest\" option must be a string when \"fd\" is not supplied",
            ))
        }
    };
    let min_length = match read_stream_option(rt, opts, "minLength")? {
        Value::Undefined => 16 * 1024,
        Value::Number(n) if n.is_finite() && n >= 0.0 && n < 16.0 * 1024.0 => n as usize,
        _ => {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "RangeError",
                "ERR_OUT_OF_RANGE",
                "The value of \"minLength\" is out of range",
            ))
        }
    };
    if matches!(read_stream_option(rt, opts, "mkdir")?, Value::Boolean(true)) {
        if let Some(path) = path.as_deref() {
            if let Some(parent) = std::path::Path::new(path).parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| fs_throw(rt, "mkdir", &parent.to_string_lossy(), error))?;
            }
        }
    }
    let obj =
        make_write_stream_with_adapter_validation(rt, path, Some(Value::Object(opts)), false)?;
    let write = match rt.object_get(obj, "write") {
        Value::Object(write) => write,
        _ => unreachable!("WriteStream owns a callable write method"),
    };
    rt.set_engine_sentinel(obj, "__cruft_utf8_stream", Value::Boolean(true));
    rt.set_engine_sentinel(obj, "__cruft_utf8_destroyed", Value::Boolean(false));

    rt.set_engine_sentinel(obj, "__cruft_utf8_writer", Value::Object(write));
    rt.object_set(obj, "minLength".into(), Value::Number(min_length as f64));
    let max_length = match read_stream_option(rt, opts, "maxLength")? {
        Value::Number(value) if value.is_finite() && value >= 0.0 => value,
        _ => 16.0 * 1024.0,
    };
    rt.object_set(obj, "maxLength".into(), Value::Number(max_length));
    let periodic_flush = match read_stream_option(rt, opts, "periodicFlush")? {
        Value::Number(value) if value.is_finite() && value >= 0.0 => value,
        _ => 0.0,
    };
    rt.object_set(obj, "periodicFlush".into(), Value::Number(periodic_flush));

    rt.enqueue_host_phase_rooted(
        HostEnqueuePhase::HostCompletionMacrotask,
        "fs.Utf8Stream ready",
        vec![obj],
        move |rt| {
            fs_emit(rt, obj, "ready", Vec::new());
            Ok(())
        },
    );
    register_method(rt, obj, "reopen", |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let target = match args.first() {
            Some(Value::String(path)) => path.as_str().to_string(),
            Some(_) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"file\" argument must be a string",
                ))
            }
            None => match rt.object_get(this, "file") {
                Value::String(path) => path.as_str().to_string(),
                _ => match rt.object_get(this, "path") {
                    Value::String(path) => path.as_str().to_string(),
                    _ => {
                        return Err(crate::node_stubs::node_code_error(
                            rt,
                            "Error",
                            "ERR_INVALID_STATE",
                            "Cannot reopen a stream without a file path",
                        ))
                    }
                },
            },
        };
        if let Value::Number(fd) = rt.object_get(this, "fd") {
            let _ = rt.node_fs_fd_remove(fd as i32);
        }
        let mut open = std::fs::OpenOptions::new();
        open.write(true).create(true).truncate(true);
        let file = open
            .open(&target)
            .map_err(|error| fs_throw(rt, "open", &target, error))?;
        let fd = rt.node_fs_fd_insert(file).0;
        rt.object_set(this, "fd".into(), Value::Number(fd as f64));
        rt.object_set(
            this,
            "file".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(target))),
        );
        rt.object_set(this, "pending".into(), Value::Boolean(true));
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "fs.Utf8Stream reopen",
            vec![this],
            move |rt| {
                rt.object_set(this, "pending".into(), Value::Boolean(false));
                fs_emit(rt, this, "ready", Vec::new());
                Ok(())
            },
        );
        Ok(Value::Object(this))
    });
    register_method(rt, obj, "flushSync", |rt, _args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if matches!(
            rt.object_get(this, "__cruft_utf8_destroyed"),
            Value::Boolean(true)
        ) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "Error",
                "ERR_STREAM_DESTROYED",
                "Cannot flush a stream after it was destroyed",
            ));
        }

        Ok(Value::Undefined)
    });
    register_method(rt, obj, "flush", |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let callback = args.first().filter(|value| rt.is_callable(value)).cloned();
        let mut roots = vec![this];
        if let Some(Value::Object(callback)) = &callback {
            roots.push(*callback);
        }
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "fs.Utf8Stream flush",
            roots,
            move |rt| {
                fs_emit(rt, this, "drain", Vec::new());
                if let Some(callback) = callback {
                    rt.call_function(callback, Value::Object(this), Vec::new())?;
                }
                Ok(())
            },
        );
        Ok(Value::Undefined)
    });

    register_method(rt, obj, "write", move |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Boolean(false));
        };
        if matches!(
            rt.object_get(this, "__cruft_utf8_destroyed"),
            Value::Boolean(true)
        ) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "Error",
                "ERR_STREAM_DESTROYED",
                "Cannot call write after a stream was destroyed",
            ));
        }
        let writer = rt.object_get(this, "__cruft_utf8_writer");
        let wrote = rt.call_function(writer, Value::Object(this), args.to_vec())?;
        let byte_len = match args.first() {
            Some(value) if !rt.is_callable(value) => value_to_bytes(rt, value, None).len(),
            _ => 0,
        };

        let needs_drain = min_length == 0 || byte_len >= min_length;
        let backpressured = byte_len >= 16 * 1024;
        if needs_drain {
            rt.enqueue_host_phase_rooted(
                HostEnqueuePhase::HostCompletionMacrotask,
                "fs.Utf8Stream drain",
                vec![this],
                move |rt| {
                    fs_emit(rt, this, "drain", Vec::new());
                    Ok(())
                },
            );
        }
        if matches!(wrote, Value::Boolean(false)) {
            return Ok(wrote);
        }
        Ok(Value::Boolean(!backpressured))
    });
    register_method(rt, obj, "destroy", |rt, _args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if matches!(
            rt.object_get(this, "__cruft_utf8_destroyed"),
            Value::Boolean(true)
        ) {
            return Ok(Value::Object(this));
        }
        rt.set_engine_sentinel(this, "__cruft_utf8_destroyed", Value::Boolean(true));
        let fd = match rt.object_get(this, "fd") {
            Value::Number(fd) => Some(fd as i32),
            _ => None,
        };
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "fs.Utf8Stream destroy",
            vec![this],
            move |rt| {
                if let Some(fd) = fd {
                    let _ = rt.node_fs_fd_remove(fd);
                }
                rt.object_set(this, "fd".into(), Value::Null);
                rt.object_set(this, "closed".into(), Value::Boolean(true));
                fs_emit(rt, this, "close", Vec::new());
                Ok(())
            },
        );
        Ok(Value::Object(this))
    });
    Ok(obj)
}

fn stat_current_mode(rt: &mut Runtime) -> u32 {
    match rt.current_this() {
        Value::Object(this) => match rt.object_get(this, "mode") {
            Value::Number(n) => n as u32,

            Value::BigInt(b) => b.to_decimal().parse::<u64>().unwrap_or(0) as u32,
            _ => 0,
        },
        _ => 0,
    }
}

fn dirent_current_type(rt: &mut Runtime) -> u32 {
    match rt.current_this() {
        Value::Object(this) => match rt.object_get(this, "__dirent_type") {
            Value::Number(n) => n as u32,
            _ => 0,
        },
        _ => 0,
    }
}

fn link_fs_class_prototype(rt: &mut Runtime, o: ObjectRef, class: &str) {
    if let Value::Object(fs_global) = rt.global_get("fs") {
        let ctor = if class == "FileHandle" {
            rt.object_get(fs_global, "__cruft_file_handle_ctor")
        } else {
            rt.object_get(fs_global, class)
        };
        if let Value::Object(ctor) = ctor {
            if let Value::Object(proto) = rt.object_get(ctor, "prototype") {
                rt.set_object_prototype_internal(o, Some(proto));
            }
        }
    }
}

fn install_lazy_date_field(rt: &mut Runtime, o: ObjectRef, key: &str, ms_key: &str) {
    use rusty_js_runtime::value::{PropertyDescriptor, PropertyKey};
    let key_owned = key.to_string();
    let ms_key_owned = ms_key.to_string();
    let getter = crate::register::make_callable(rt, &format!("get {key}"), move |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(t) => t,
            other => return Ok(other),
        };
        let ms = match rt.object_get(this, &ms_key_owned) {
            Value::Number(n) => n,
            Value::BigInt(b) => b.to_f64(),
            _ => 0.0,
        };
        let date = match rt.global_get("Date") {
            Value::Object(ctor) => rt
                .construct(Value::Object(ctor), vec![Value::Number(ms)])
                .unwrap_or(Value::Undefined),
            _ => Value::Undefined,
        };

        rt.obj_mut(this).dict_mut().insert(
            PropertyKey::String(key_owned.clone()),
            PropertyDescriptor {
                value: date.clone(),
                writable: true,
                enumerable: true,
                configurable: true,
                getter: None,
                setter: None,
            },
        );
        Ok(date)
    });
    rt.obj_mut(o).dict_mut().insert(
        PropertyKey::String(key.to_string()),
        PropertyDescriptor {
            value: Value::Undefined,
            writable: false,
            enumerable: false,
            configurable: true,
            getter: Some(Value::Object(getter)),
            setter: None,
        },
    );
}

fn link_stats_prototype(rt: &mut Runtime, o: ObjectRef) {
    if let Value::Object(fs_global) = rt.global_get("fs") {
        if let Value::Object(stats_ctor) = rt.object_get(fs_global, "Stats") {
            if let Value::Object(proto) = rt.object_get(stats_ctor, "prototype") {
                rt.set_object_prototype_internal(o, Some(proto));
            }
        }
    }
}

pub(crate) fn stat_object(rt: &mut Runtime, md: &std::fs::Metadata) -> ObjectRef {
    let o = new_object(rt);
    rt.object_set(o, "size".into(), Value::Number(md.len() as f64));
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        rt.object_set(o, "mode".into(), Value::Number(md.mode() as f64));
        rt.object_set(o, "uid".into(), Value::Number(md.uid() as f64));
        rt.object_set(o, "gid".into(), Value::Number(md.gid() as f64));

        rt.object_set(o, "dev".into(), Value::Number(md.dev() as f64));
        rt.object_set(o, "ino".into(), Value::Number(md.ino() as f64));
        rt.object_set(o, "nlink".into(), Value::Number(md.nlink() as f64));
        rt.object_set(o, "rdev".into(), Value::Number(md.rdev() as f64));
        rt.object_set(o, "blksize".into(), Value::Number(md.blksize() as f64));
        rt.object_set(o, "blocks".into(), Value::Number(md.blocks() as f64));
    }
    #[cfg(windows)]
    {

        let ft = md.file_type();
        let mut mode: u32 = if md.permissions().readonly() {
            0o444
        } else {
            0o666
        };
        if ft.is_dir() {
            mode |= 0o111 | 0o040000;
        } else if ft.is_symlink() {
            mode |= 0o120000;
        } else {
            mode |= 0o100000;
        }
        rt.object_set(o, "mode".into(), Value::Number(mode as f64));
        rt.object_set(o, "uid".into(), Value::Number(0.0));
        rt.object_set(o, "gid".into(), Value::Number(0.0));
        for (k, v) in [
            ("dev", 0.0),
            ("ino", 0.0),
            ("nlink", 1.0),
            ("rdev", 0.0),
            ("blksize", 4096.0),
            ("blocks", (md.len() as f64 / 512.0).ceil()),
        ] {
            rt.object_set(o, k.into(), Value::Number(v));
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        rt.object_set(o, "mode".into(), Value::Number(0.0));
        rt.object_set(o, "uid".into(), Value::Number(0.0));
        rt.object_set(o, "gid".into(), Value::Number(0.0));
        for (k, v) in [
            ("dev", 0.0),
            ("ino", 0.0),
            ("nlink", 1.0),
            ("rdev", 0.0),
            ("blksize", 4096.0),
            ("blocks", (md.len() as f64 / 512.0).ceil()),
        ] {
            rt.object_set(o, k.into(), Value::Number(v));
        }
    }
    let is_file = md.is_file();
    let is_dir = md.is_dir();
    let mtime_ms = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as f64)
        .unwrap_or(0.0);
    rt.object_set(o, "mtimeMs".into(), Value::Number(mtime_ms));

    let atime_ms = md
        .accessed()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as f64)
        .unwrap_or(mtime_ms);
    let birthtime_ms = md
        .created()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as f64)
        .unwrap_or(mtime_ms);
    rt.object_set(o, "atimeMs".into(), Value::Number(atime_ms));
    rt.object_set(o, "ctimeMs".into(), Value::Number(mtime_ms));
    rt.object_set(o, "birthtimeMs".into(), Value::Number(birthtime_ms));

    let _ = (mtime_ms, atime_ms, birthtime_ms);
    for (key, ms_key) in [
        ("mtime", "mtimeMs"),
        ("ctime", "ctimeMs"),
        ("atime", "atimeMs"),
        ("birthtime", "birthtimeMs"),
    ] {
        install_lazy_date_field(rt, o, key, ms_key);
    }
    let _ = (is_file, is_dir);

    link_stats_prototype(rt, o);
    o
}

fn zero_stat_object(rt: &mut Runtime) -> ObjectRef {
    let o = new_object(rt);
    for key in [

        "dev",
        "mode",
        "nlink",
        "uid",
        "gid",
        "rdev",
        "blksize",
        "ino",
        "size",
        "blocks",
        "atimeMs",
        "mtimeMs",
        "ctimeMs",
        "birthtimeMs",
    ] {
        rt.object_set(o, key.into(), Value::Number(0.0));
    }

    o
}

fn zero_bigint_stat_object(rt: &mut Runtime) -> ObjectRef {
    let o = new_object(rt);
    let zero = || Value::BigInt(Rc::new(rusty_js_runtime::bigint::JsBigInt::from_u64(0)));
    for key in [
        "dev",
        "mode",
        "nlink",
        "uid",
        "gid",
        "rdev",
        "blksize",
        "ino",
        "size",
        "blocks",
        "atimeMs",
        "mtimeMs",
        "ctimeMs",
        "birthtimeMs",
        "atimeNs",
        "mtimeNs",
        "ctimeNs",
        "birthtimeNs",
    ] {
        rt.object_set(o, key.into(), zero());
    }
    for (key, ms_key) in [
        ("mtime", "mtimeMs"),
        ("ctime", "ctimeMs"),
        ("atime", "atimeMs"),
        ("birthtime", "birthtimeMs"),
    ] {
        install_lazy_date_field(rt, o, key, ms_key);
    }
    if let Value::Object(fs_global) = rt.global_get("fs") {
        if let Value::Object(proto) = rt.object_get(fs_global, "__bigintstats_proto") {
            rt.set_object_prototype_internal(o, Some(proto));
        }
    }
    o
}

fn stat_object_opt(rt: &mut Runtime, md: &std::fs::Metadata, bigint: bool) -> ObjectRef {
    let o = stat_object(rt, md);
    if !bigint {
        return o;
    }
    let bi = |v: u64| -> Value {
        Value::BigInt(std::rc::Rc::new(
            rusty_js_runtime::bigint::JsBigInt::from_u64(v),
        ))
    };

    let ms_of = |rt: &mut Runtime, k: &str| -> f64 {
        match rt.object_get(o, k) {
            Value::Number(n) => n,
            _ => 0.0,
        }
    };
    let atime_ms = ms_of(rt, "atimeMs");
    let mtime_ms = ms_of(rt, "mtimeMs");
    let ctime_ms = ms_of(rt, "ctimeMs");
    let birthtime_ms = ms_of(rt, "birthtimeMs");
    for key in [
        "dev",
        "mode",
        "nlink",
        "uid",
        "gid",
        "rdev",
        "blksize",
        "ino",
        "size",
        "blocks",
        "atimeMs",
        "mtimeMs",
        "ctimeMs",
        "birthtimeMs",
    ] {
        if let Value::Number(n) = rt.object_get(o, key) {
            let v = if n < 0.0 { 0 } else { n as u64 };
            rt.object_set(o, key.into(), bi(v));
        }
    }

    for (ns_key, ms) in [
        ("atimeNs", atime_ms),
        ("mtimeNs", mtime_ms),
        ("ctimeNs", ctime_ms),
        ("birthtimeNs", birthtime_ms),
    ] {
        let ns = if ms < 0.0 {
            0
        } else {
            (ms * 1_000_000.0) as u64
        };
        rt.object_set(o, ns_key.into(), bi(ns));
    }

    if let Value::Object(fs_global) = rt.global_get("fs") {
        if let Value::Object(proto) = rt.object_get(fs_global, "__bigintstats_proto") {
            rt.set_object_prototype_internal(o, Some(proto));
        }
    }
    o
}

fn dirent_object(
    rt: &mut Runtime,
    name: &str,
    parent_path: &str,
    ftype: Option<std::fs::FileType>,
) -> ObjectRef {
    let o = new_object(rt);
    rt.object_set(
        o,
        "name".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            name.to_string(),
        ))),
    );
    rt.object_set(
        o,
        "parentPath".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            parent_path.to_string(),
        ))),
    );

    let ifmt: u32 = match ftype {
        Some(f) if f.is_dir() => 0o040000,
        Some(f) if f.is_symlink() => 0o120000,
        Some(f) if f.is_file() => 0o100000,
        _ => 0,
    };
    rt.obj_mut(o)
        .set_own_internal("__dirent_type".into(), Value::Number(ifmt as f64));
    link_fs_class_prototype(rt, o, "Dirent");
    o
}

fn fs_iterator_result(rt: &mut Runtime, value: Value, done: bool) -> Value {
    let result = new_object(rt);
    rt.object_set(result, "value".into(), value);
    rt.object_set(result, "done".into(), Value::Boolean(done));
    Value::Object(result)
}

fn fs_watch_iterator_finish(rt: &mut Runtime, iter: ObjectRef) {
    if matches!(
        rt.object_get(iter, "__cruft_fsp_watch_done"),
        Value::Boolean(true)
    ) {
        return;
    }
    rt.set_engine_sentinel(iter, "__cruft_fsp_watch_done", Value::Boolean(true));
    if let Value::Object(waiter) = rt.object_get(iter, "__cruft_fsp_watch_waiter") {
        rt.set_engine_sentinel(iter, "__cruft_fsp_watch_waiter", Value::Undefined);
        let result = fs_iterator_result(rt, Value::Undefined, true);
        resolve_promise(rt, waiter, result);
    }
}

fn fs_watch_iterator_abort(rt: &mut Runtime, iter: ObjectRef, cause: Value) {
    if matches!(
        rt.object_get(iter, "__cruft_fsp_watch_done"),
        Value::Boolean(true)
    ) {
        return;
    }
    let error =
        rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", "The operation was aborted")
            .map(Value::Object)
            .unwrap_or_else(|| {
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "The operation was aborted",
                )))
            });
    if let Value::Object(error) = error {
        rt.object_set(
            error,
            "name".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "AbortError",
            ))),
        );
        rt.object_set(
            error,
            "code".into(),
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "ABORT_ERR",
            ))),
        );
        if !matches!(cause, Value::Undefined) {
            rt.object_set(error, "cause".into(), cause);
        }
        rt.set_engine_sentinel(iter, "__cruft_fsp_watch_error", Value::Object(error));
    } else {
        rt.set_engine_sentinel(iter, "__cruft_fsp_watch_error", error);
    }
    rt.set_engine_sentinel(iter, "__cruft_fsp_watch_done", Value::Boolean(true));
    if let Value::Object(waiter) = rt.object_get(iter, "__cruft_fsp_watch_waiter") {
        rt.set_engine_sentinel(iter, "__cruft_fsp_watch_waiter", Value::Undefined);
        reject_promise(rt, waiter, rt.object_get(iter, "__cruft_fsp_watch_error"));
    }
}

fn fs_watch_iterator_push(rt: &mut Runtime, iter: ObjectRef, event_type: Value, filename: Value) {
    if matches!(
        rt.object_get(iter, "__cruft_fsp_watch_done"),
        Value::Boolean(true)
    ) {
        return;
    }
    let record = new_object(rt);
    rt.object_set(record, "eventType".into(), event_type);
    rt.object_set(record, "filename".into(), filename);
    if let Value::Object(waiter) = rt.object_get(iter, "__cruft_fsp_watch_waiter") {
        rt.set_engine_sentinel(iter, "__cruft_fsp_watch_waiter", Value::Undefined);
        let result = fs_iterator_result(rt, Value::Object(record), false);
        resolve_promise(rt, waiter, result);
        return;
    }
    if let Value::Object(queue) = rt.object_get(iter, "__cruft_fsp_watch_queue") {
        let len = rt.array_length(queue);
        rt.object_set(queue, len.to_string(), Value::Object(record));
        rt.object_set(queue, "length".into(), Value::Number((len + 1) as f64));
    }
}

fn fs_watch_iterator_take(rt: &mut Runtime, iter: ObjectRef) -> Option<Value> {
    let Value::Object(queue) = rt.object_get(iter, "__cruft_fsp_watch_queue") else {
        return None;
    };
    let len = rt.array_length(queue);
    if len == 0 {
        return None;
    }
    let value = rt.object_get(queue, "0");
    for index in 1..len {
        let next = rt.object_get(queue, &index.to_string());
        rt.object_set(queue, (index - 1).to_string(), next);
    }
    rt.object_set(queue, (len - 1).to_string(), Value::Undefined);
    rt.object_set(queue, "length".into(), Value::Number((len - 1) as f64));
    Some(value)
}

fn install_dir_async_iterator(rt: &mut Runtime, dir: ObjectRef) {
    register_method_internal(rt, dir, "@@asyncIterator", |rt, _args| {
        let dir = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Undefined),
        };
        let iter = new_object(rt);
        rt.set_engine_sentinel(iter, "__cruft_dir", Value::Object(dir));
        register_method(rt, iter, "next", |rt, _args| {
            let iter = match rt.current_this() {
                Value::Object(id) => id,
                _ => return Ok(Value::Undefined),
            };
            let dir = match rt.object_get(iter, "__cruft_dir") {
                Value::Object(id) => id,
                _ => return Ok(Value::Undefined),
            };
            let p = new_promise(rt);
            let read_sync = rt.object_get(dir, "readSync");
            let entry = if rt.is_callable(&read_sync) {
                rt.call_function(read_sync, Value::Object(dir), Vec::new())?
            } else {
                Value::Null
            };
            let done = matches!(entry, Value::Null | Value::Undefined);
            if done {
                let close = rt.object_get(dir, "close");
                if rt.is_callable(&close) {
                    let _ = rt.call_function(close, Value::Object(dir), Vec::new());
                }
            }
            let value = if done { Value::Undefined } else { entry };
            let result = fs_iterator_result(rt, value, done);
            resolve_promise(rt, p, result);
            Ok(Value::Object(p))
        });
        register_method(rt, iter, "return", |rt, _args| {
            if let Value::Object(iter) = rt.current_this() {
                if let Value::Object(dir) = rt.object_get(iter, "__cruft_dir") {
                    let close = rt.object_get(dir, "close");
                    if rt.is_callable(&close) {
                        let _ = rt.call_function(close, Value::Object(dir), Vec::new());
                    }
                }
            }
            let p = new_promise(rt);
            let result = fs_iterator_result(rt, Value::Undefined, true);
            resolve_promise(rt, p, result);
            Ok(Value::Object(p))
        });
        register_method_internal(rt, iter, "@@asyncIterator", |rt, _args| {
            Ok(rt.current_this())
        });
        Ok(Value::Object(iter))
    });
}

fn collect_readdir(
    base: &std::path::Path,
    recursive: bool,
) -> std::io::Result<Vec<(String, String, String, std::fs::FileType)>> {
    fn walk(
        cur: &std::path::Path,
        prefix: &str,
        recursive: bool,
        out: &mut Vec<(String, String, String, std::fs::FileType)>,
    ) -> std::io::Result<()> {
        for entry in std::fs::read_dir(cur)?.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            let Ok(ft) = entry.file_type() else { continue };
            out.push((rel.clone(), cur.to_string_lossy().into_owned(), name, ft));
            if recursive && ft.is_dir() {
                walk(&entry.path(), &rel, recursive, out)?;
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(base, "", recursive, &mut out)?;
    Ok(out)
}

fn mkdtemp_suffix(attempt: u64) -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);

    let mut z = nanos
        .wrapping_add(attempt.wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    let mut out = String::with_capacity(6);
    for _ in 0..6 {
        out.push(CHARS[(z % 62) as usize] as char);
        z /= 62;
    }
    out
}

fn utimes_arg_secs(rt: &Runtime, v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => *n,
        Some(Value::Object(id)) => match rt.object_get(*id, "__date_ms") {
            Value::Number(ms) => ms / 1000.0,
            _ => 0.0,
        },
        Some(Value::String(s)) => s.as_str().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn dir_async_operation_count(rt: &Runtime, dir: ObjectRef) -> usize {
    match rt.object_get(dir, "__cruft_dir_async_operations") {
        Value::Number(count) if count > 0.0 => count as usize,
        _ => 0,
    }
}

fn dir_take_entry(rt: &mut Runtime, dir: ObjectRef) -> Result<Value, RuntimeError> {
    if matches!(
        rt.object_get(dir, "__cruft_dir_closed"),
        Value::Boolean(true)
    ) {
        return Err(crate::node_stubs::node_code_error(
            rt,
            "Error",
            "ERR_DIR_CLOSED",
            "Directory handle was closed",
        ));
    }
    let entries = match rt.object_get(dir, "__entries") {
        Value::Object(id) => id,
        _ => return Ok(Value::Null),
    };
    let cur = match rt.object_get(dir, "__cursor") {
        Value::Number(n) => n as usize,
        _ => 0,
    };
    let len = match rt.object_get(entries, "length") {
        Value::Number(n) => n as usize,
        _ => 0,
    };
    if cur >= len {
        return Ok(Value::Null);
    }
    let entry = rt.object_get(entries, &cur.to_string());
    rt.object_set(dir, "__cursor".into(), Value::Number((cur + 1) as f64));
    Ok(entry)
}

fn opendir_recursive_option(rt: &mut Runtime, args: &[Value]) -> Result<bool, RuntimeError> {
    match args.get(1) {
        Some(Value::Object(options)) => Ok(matches!(
            read_stream_option(rt, *options, "recursive")?,
            Value::Boolean(true)
        )),
        _ => Ok(false),
    }
}

fn dir_object(rt: &mut Runtime, path: String, recursive: bool) -> Result<ObjectRef, RuntimeError> {

    fn collect(
        directory: &std::path::Path,
        recursive: bool,
        entries: &mut Vec<(String, String, Option<std::fs::FileType>)>,
    ) -> std::io::Result<()> {
        for entry in std::fs::read_dir(directory)? {
            let Ok(entry) = entry else { continue };
            let file_type = entry.file_type().ok();
            let child_path = entry.path();
            entries.push((
                entry.file_name().to_string_lossy().into_owned(),
                directory.to_string_lossy().into_owned(),
                file_type,
            ));
            if recursive && file_type.is_some_and(|kind| kind.is_dir()) {
                collect(&child_path, true, entries)?;
            }
        }
        Ok(())
    }

    let mut entries = Vec::new();
    collect(std::path::Path::new(&path), recursive, &mut entries)
        .map_err(|e| fs_io_throw(rt, "opendir", e))?;
    let dir = new_object(rt);
    rt.obj_mut(dir).set_own_internal(
        "path".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            path.clone(),
        ))),
    );
    let entries_arr = rt.alloc_object(Object::new_array());
    for (i, (name, parent_path, ftype)) in entries.iter().enumerate() {
        let de = dirent_object(rt, name, parent_path, *ftype);
        rt.object_set(entries_arr, i.to_string(), Value::Object(de));
    }
    rt.object_set(
        entries_arr,
        "length".into(),
        Value::Number(entries.len() as f64),
    );
    rt.obj_mut(dir)
        .set_own_internal("__entries".into(), Value::Object(entries_arr));
    rt.obj_mut(dir)
        .set_own_internal("__cursor".into(), Value::Number(0.0));
    rt.set_engine_sentinel(dir, "__cruft_dir_closed", Value::Boolean(false));
    rt.set_engine_sentinel(dir, "__cruft_dir_async_operations", Value::Number(0.0));
    register_method_internal(rt, dir, "read", |rt, args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Null),
        };
        let callback = match args.first() {
            None => None,
            Some(value) if rt.is_callable(value) => Some(value.clone()),
            Some(Value::String(value)) => return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                &format!(
                    "The \"callback\" argument must be of type function. Received type string ('{}')",
                    value.as_str()
                ),
            )),
            Some(Value::Null) => return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"callback\" argument must be of type function. Received null",
            )),
            Some(_) => return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"callback\" argument must be of type function",
            )),
        };
        let operations = dir_async_operation_count(rt, this);
        rt.set_engine_sentinel(
            this,
            "__cruft_dir_async_operations",
            Value::Number((operations + 1) as f64),
        );
        if let Some(callback) = callback {
            let Value::Object(callback_root) = callback.clone() else {
                unreachable!("callable directory callback must be an object");
            };
            rt.enqueue_microtask_rooted(
                "Dir.read callback",
                vec![this, callback_root],
                move |rt| {
                    let result = dir_take_entry(rt, this);
                    let operations = dir_async_operation_count(rt, this);
                    rt.set_engine_sentinel(
                        this,
                        "__cruft_dir_async_operations",
                        Value::Number(operations.saturating_sub(1) as f64),
                    );
                    let outcome = match result {
                        Ok(entry) => vec![Value::Null, entry],
                        Err(error) => vec![fs_rejection_value(error)],
                    };
                    call_node_callback(rt, Some(callback), outcome, None)?;
                    Ok(())
                },
            );
            return Ok(Value::Undefined);
        }
        let promise = new_promise(rt);
        rt.enqueue_microtask_rooted("Dir.read promise", vec![this, promise], move |rt| {
            let result = dir_take_entry(rt, this);
            let operations = dir_async_operation_count(rt, this);
            rt.set_engine_sentinel(
                this,
                "__cruft_dir_async_operations",
                Value::Number(operations.saturating_sub(1) as f64),
            );
            match result {
                Ok(entry) => resolve_promise(rt, promise, entry),
                Err(error) => reject_promise(rt, promise, fs_rejection_value(error)),
            }
            Ok(())
        });
        Ok(Value::Object(promise))
    });
    register_method_internal(rt, dir, "close", |rt, args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        let callback = match args.first() {
            None => None,
            Some(value) if rt.is_callable(value) => Some(value.clone()),
            Some(_) => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"callback\" argument must be of type function",
                ))
            }
        };
        let operations = dir_async_operation_count(rt, this);
        rt.set_engine_sentinel(
            this,
            "__cruft_dir_async_operations",
            Value::Number((operations + 1) as f64),
        );
        if let Some(callback) = callback {
            let Value::Object(callback_root) = callback.clone() else {
                unreachable!("callable directory callback must be an object");
            };
            rt.enqueue_microtask_rooted(
                "Dir.close callback",
                vec![this, callback_root],
                move |rt| {
                    let result = if matches!(
                        rt.object_get(this, "__cruft_dir_closed"),
                        Value::Boolean(true)
                    ) {
                        Err(crate::node_stubs::node_code_error(
                            rt,
                            "Error",
                            "ERR_DIR_CLOSED",
                            "Directory handle was closed",
                        ))
                    } else {
                        rt.set_engine_sentinel(this, "__cruft_dir_closed", Value::Boolean(true));
                        Ok(())
                    };
                    let operations = dir_async_operation_count(rt, this);
                    rt.set_engine_sentinel(
                        this,
                        "__cruft_dir_async_operations",
                        Value::Number(operations.saturating_sub(1) as f64),
                    );
                    let outcome = match result {
                        Ok(()) => vec![Value::Null],
                        Err(error) => vec![fs_rejection_value(error)],
                    };
                    call_node_callback(rt, Some(callback), outcome, None)?;
                    Ok(())
                },
            );
            return Ok(Value::Undefined);
        }
        let promise = new_promise(rt);
        rt.enqueue_microtask_rooted("Dir.close promise", vec![this, promise], move |rt| {
            let result = if matches!(
                rt.object_get(this, "__cruft_dir_closed"),
                Value::Boolean(true)
            ) {
                Err(crate::node_stubs::node_code_error(
                    rt,
                    "Error",
                    "ERR_DIR_CLOSED",
                    "Directory handle was closed",
                ))
            } else {
                rt.set_engine_sentinel(this, "__cruft_dir_closed", Value::Boolean(true));
                Ok(())
            };
            let operations = dir_async_operation_count(rt, this);
            rt.set_engine_sentinel(
                this,
                "__cruft_dir_async_operations",
                Value::Number(operations.saturating_sub(1) as f64),
            );
            match result {
                Ok(()) => resolve_promise(rt, promise, Value::Undefined),
                Err(error) => reject_promise(rt, promise, fs_rejection_value(error)),
            }
            Ok(())
        });
        Ok(Value::Object(promise))
    });

    register_method_internal(rt, dir, "readSync", |rt, _args| {
        let this = match rt.current_this() {
            Value::Object(id) => id,
            _ => return Ok(Value::Null),
        };
        if dir_async_operation_count(rt, this) != 0 {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "Error",
                "ERR_DIR_CONCURRENT_OPERATION",
                "Cannot use synchronous directory operation while an asynchronous operation is in progress",
            ));
        }
        if matches!(
            rt.object_get(this, "__cruft_dir_closed"),
            Value::Boolean(true)
        ) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "Error",
                "ERR_DIR_CLOSED",
                "Directory handle was closed",
            ));
        }
        let entries = match rt.object_get(this, "__entries") {
            Value::Object(id) => id,
            _ => return Ok(Value::Null),
        };
        let cur = match rt.object_get(this, "__cursor") {
            Value::Number(n) => n as usize,
            _ => 0,
        };
        let len = match rt.object_get(entries, "length") {
            Value::Number(n) => n as usize,
            _ => 0,
        };
        if cur >= len {
            return Ok(Value::Null);
        }
        let entry = rt.object_get(entries, &cur.to_string());
        rt.object_set(this, "__cursor".into(), Value::Number((cur + 1) as f64));
        Ok(entry)
    });
    register_method_internal(rt, dir, "closeSync", |rt, _args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if dir_async_operation_count(rt, this) != 0 {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "Error",
                "ERR_DIR_CONCURRENT_OPERATION",
                "Cannot use synchronous directory operation while an asynchronous operation is in progress",
            ));
        }
        if matches!(
            rt.object_get(this, "__cruft_dir_closed"),
            Value::Boolean(true)
        ) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "Error",
                "ERR_DIR_CLOSED",
                "Directory handle was closed",
            ));
        }
        rt.set_engine_sentinel(this, "__cruft_dir_closed", Value::Boolean(true));
        Ok(Value::Undefined)
    });

    register_method_internal(rt, dir, "@@asyncDispose", |rt, _args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if matches!(
            rt.object_get(this, "__cruft_dir_closed"),
            Value::Boolean(true)
        ) {
            let promise = new_promise(rt);
            resolve_promise(rt, promise, Value::Undefined);
            return Ok(Value::Object(promise));
        }
        let close = rt.object_get(this, "close");
        rt.call_function(close, Value::Object(this), Vec::new())
    });
    register_method_internal(rt, dir, "@@dispose", |rt, _args| {
        let Value::Object(this) = rt.current_this() else {
            return Ok(Value::Undefined);
        };
        if matches!(
            rt.object_get(this, "__cruft_dir_closed"),
            Value::Boolean(true)
        ) {
            return Ok(Value::Undefined);
        }
        let close_sync = rt.object_get(this, "closeSync");
        rt.call_function(close_sync, Value::Object(this), Vec::new())
    });
    let async_dispose = rt.object_get(dir, "@@asyncDispose");
    let dispose = rt.object_get(dir, "@@dispose");
    if let Value::Object(symbol_ctor) = rt.global_get("Symbol") {
        if let Value::Symbol(symbol) = rt.object_get(symbol_ctor, "asyncDispose") {
            rt.obj_mut(dir).dict_mut().insert(
                PropertyKey::Symbol(symbol),
                PropertyDescriptor {
                    value: async_dispose,
                    writable: true,
                    enumerable: false,
                    configurable: true,
                    getter: None,
                    setter: None,
                },
            );
        }
        if let Value::Symbol(symbol) = rt.object_get(symbol_ctor, "dispose") {
            rt.obj_mut(dir).dict_mut().insert(
                PropertyKey::Symbol(symbol),
                PropertyDescriptor {
                    value: dispose,
                    writable: true,
                    enumerable: false,
                    configurable: true,
                    getter: None,
                    setter: None,
                },
            );
        }
    }
    install_dir_async_iterator(rt, dir);

    link_fs_class_prototype(rt, dir, "Dir");
    Ok(dir)
}

fn reject_io(rt: &mut Runtime, p: ObjectRef, syscall: &str, path: &str, e: std::io::Error) {
    let code = io_err_code(&e);
    let desc = node_strerror(code)
        .map(str::to_string)
        .unwrap_or_else(|| e.to_string());
    let msg = format!("{code}: {desc}, {syscall} '{path}'");
    let err = fs_error_object_full(rt, code, &msg, Some(syscall), Some(path));
    reject_promise(rt, p, err);
}

pub fn install_canonical(rt: &mut Runtime) {
    let ns = new_object(rt);

    register_method(rt, ns, "read", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Read(path.clone().into()))?;
        let encoding = arg_encoding(rt, args, 1);
        let p = new_promise(rt);
        match std::fs::read(&path) {
            Ok(bytes) => {
                let v = bytes_to_value(rt, &bytes, encoding.as_deref());
                resolve_promise(rt, p, v);
            }
            Err(e) => reject_io(rt, p, "open", &path, e),
        }
        Ok(Value::Object(p))
    });

    register_method(rt, ns, "write", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Write(path.clone().into()))?;
        let encoding = arg_encoding(rt, args, 2);
        let data = args.get(1).cloned().unwrap_or(Value::Undefined);
        let bytes = value_to_bytes(rt, &data, encoding.as_deref());
        let p = new_promise(rt);
        match std::fs::write(&path, &bytes) {
            Ok(()) => resolve_promise(rt, p, Value::Undefined),
            Err(e) => reject_io(rt, p, "open", &path, e),
        }
        Ok(Value::Object(p))
    });

    register_method(rt, ns, "stat", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Stat(path.clone().into()))?;
        let p = new_promise(rt);
        match std::fs::metadata(&path) {
            Ok(md) => {
                let s = stat_object(rt, &md);
                resolve_promise(rt, p, Value::Object(s));
            }
            Err(e) => reject_io(rt, p, "stat", &path, e),
        }
        Ok(Value::Object(p))
    });

    register_method(rt, ns, "readdir", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::List(path.clone().into()))?;
        let p = new_promise(rt);
        match std::fs::read_dir(&path) {
            Ok(iter) => {
                let arr = rt.alloc_object(Object::new_array());
                let mut i = 0usize;
                for entry in iter.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    rt.object_set(
                        arr,
                        i.to_string(),
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(name))),
                    );
                    i += 1;
                }
                rt.object_set(arr, "length".into(), Value::Number(i as f64));
                resolve_promise(rt, p, Value::Object(arr));
            }
            Err(e) => reject_io(rt, p, "scandir", &path, e),
        }
        Ok(Value::Object(p))
    });

    register_method(rt, ns, "mkdir", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Mkdir(path.clone().into()))?;
        let recursive = matches!(args.get(1), Some(Value::Boolean(true)));
        let p = new_promise(rt);
        let res = if recursive {
            std::fs::create_dir_all(&path)
        } else {
            std::fs::create_dir(&path)
        };
        match res {
            Ok(()) => resolve_promise(rt, p, Value::Undefined),
            Err(e) => reject_io(rt, p, "mkdir", &path, e),
        }
        Ok(Value::Object(p))
    });

    register_method(rt, ns, "remove", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Remove(path.clone().into()))?;
        let p = new_promise(rt);
        let is_dir = std::fs::metadata(&path)
            .map(|m| m.is_dir())
            .unwrap_or(false);
        let res = if is_dir {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        match res {
            Ok(()) => resolve_promise(rt, p, Value::Undefined),
            Err(e) => reject_io(rt, p, "unlink", &path, e),
        }
        Ok(Value::Object(p))
    });

    register_method(rt, ns, "exists", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Stat(path.clone().into()))?;
        let p = new_promise(rt);
        let exists = std::fs::metadata(&path).is_ok();
        resolve_promise(rt, p, Value::Boolean(exists));
        Ok(Value::Object(p))
    });

    rt.define_global_property("__cruft_fs", Value::Object(ns));
}

fn trace_startup_snapshot_fs_install_phase(phase: &str, phase_start: &mut Instant) {
    if matches!(
        std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE_INTERNAL").as_deref(),
        Ok("1")
    ) {
        eprintln!(
            "CRUFT_STARTUP_SNAPSHOT_TRACE phase=restore.named_baseline.fs.install.{phase} elapsed_ns={}",
            phase_start.elapsed().as_nanos()
        );
    }
    *phase_start = Instant::now();
}

pub fn install(rt: &mut Runtime) {
    let mut phase_start = Instant::now();
    let fs = new_object(rt);
    let _fs_root = rt.push_temporary_value_roots(&[Value::Object(fs)]);

    register_method_on_rooted_host(rt, fs, "readFileSync", |rt, args| {

        if let Some(Value::Number(n)) = args.first() {
            use std::io::Read;
            let fd = *n as i32;
            let encoding = arg_encoding(rt, args, 1);
            let mut buf = Vec::new();
            let res = match rt.node_fs_fd_get_mut(fd) {
                Some(file) => file.lock().unwrap().read_to_end(&mut buf),
                None => {

                    return Err(RuntimeError::Thrown(fs_error_object_full(
                        rt,
                        "EBADF",
                        "EBADF: bad file descriptor, fstat",
                        Some("fstat"),
                        None,
                    )));
                }
            };
            return match res {
                Ok(_) => {
                    readfile_value_with_caller_buffer(rt, &buf, args.get(1), encoding.as_deref())
                }
                Err(e) => Err(fs_io_throw(rt, "read", e)),
            };
        }
        let path = required_stat_path(rt, args, "readFileSync")?;
        check_fs(rt, caps::FsOp::Read(path.clone().into()))?;
        let encoding = arg_encoding(rt, args, 1);
        let flag = match args.get(1) {
            Some(Value::Object(options)) => match rt.object_get(*options, "flag") {
                Value::String(flag) => flag.as_str().to_string(),
                _ => "r".to_string(),
            },
            _ => "r".to_string(),
        };
        let read = || -> std::io::Result<Vec<u8>> {
            use std::io::Read;
            if flag == "r" {
                return std::fs::read(&path);
            }
            let mut options = std::fs::OpenOptions::new();
            match flag.as_str() {
                "a+" => {
                    options.read(true).append(true).create(true);
                }
                "a" => {
                    options.read(true).append(true).create(true);
                }
                "r+" => {
                    options.read(true).write(true);
                }
                _ => {
                    options.read(true);
                }
            }
            let mut file = options.open(&path)?;
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            Ok(bytes)
        };
        if let Some(error) = fs_readfile_too_large(rt, &path) {
            return Err(error);
        }
        match read() {
            Ok(bytes) => {
                readfile_value_with_caller_buffer(rt, &bytes, args.get(1), encoding.as_deref())
            }

            Err(e) if io_err_code(&e) == "EISDIR" => Err(fs_io_throw(rt, "read", e)),
            Err(e) => Err(fs_throw(rt, "open", &path, e)),
        }
    });

    register_method_on_rooted_host(rt, fs, "writeFileSync", move |rt, args| {
        let encoding = arg_encoding(rt, args, 2);

        if let Some(Value::Number(n)) = args.first() {
            use std::io::Write as _;
            let fd = *n as i32;
            let data = required_fs_write_data_bytes(
                rt,
                args.get(1),
                encoding.as_deref(),
                "data",
                "writeFileSync",
            )?;
            let res = match rt.node_fs_fd_get_mut(fd) {
                Some(file) => file.lock().unwrap().write_all(&data),
                None => {
                    return Err(RuntimeError::Thrown(fs_error_object_full(
                        rt,
                        "EBADF",
                        "EBADF: bad file descriptor, write",
                        Some("write"),
                        None,
                    )));
                }
            };
            return match res {
                Ok(()) => Ok(Value::Undefined),
                Err(e) => Err(fs_io_throw(rt, "write", e)),
            };
        }
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Write(path.clone().into()))?;
        let data = required_fs_write_data_bytes(
            rt,
            args.get(1),
            encoding.as_deref(),
            "data",
            "writeFileSync",
        )?;

        let (flag, mode) = match args.get(2) {
            Some(Value::Object(id)) => {
                let flag = match rt.object_get(*id, "flag") {
                    Value::String(s) => s.as_str().to_string(),
                    _ => "w".to_string(),
                };
                let mode = match rt.object_get(*id, "mode") {
                    Value::Number(n) if n.is_finite() && n >= 0.0 => Some(n as u32),
                    _ => None,
                };
                (flag, mode)
            }
            _ => ("w".to_string(), None),
        };
        if matches!(args.get(1), Some(Value::String(_)))
            && matches!(encoding.as_deref(), None | Some("utf8") | Some("utf-8"))
        {
            let binding = crate::node_stubs::internal_test_fs_binding(rt);
            let write_utf8 = rt.object_get(binding, "writeFileUtf8");
            return rt.call_function(
                write_utf8,
                Value::Object(binding),
                vec![
                    args[0].clone(),
                    args[1].clone(),
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(flag))),
                    mode.map(|mode| Value::Number(mode as f64))
                        .unwrap_or(Value::Undefined),
                ],
            );
        }

        let _ = path;
        let open = rt.object_get(fs, "openSync");
        let fd = rt.call_function(
            open,
            Value::Object(fs),
            vec![
                args[0].clone(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(flag))),
                mode.map(|mode| Value::Number(mode as f64))
                    .unwrap_or(Value::Undefined),
            ],
        )?;
        let write = rt.object_get(fs, "writeSync");
        let close = rt.object_get(fs, "closeSync");
        let data_value = crate::node_stubs::intrinsic_buffer_from_bytes(rt, &data);
        let write_result = rt.call_function(write, Value::Object(fs), vec![fd.clone(), data_value]);
        let close_result = rt.call_function(close, Value::Object(fs), vec![fd]);
        write_result?;
        close_result
    });

    register_method_on_rooted_host(rt, fs, "existsSync", |rt, args| {
        let Some(path) = legacy_exists_path(rt, args) else {

            if !legacy_exists_arg_is_url(rt, args) {
                crate::process::emit_deprecation_warning_once(
                    rt,
                    "__cruft_dep0187_emitted",
                    "Passing invalid argument types to fs.existsSync is deprecated",
                    "DEP0187",
                );
            }
            return Ok(Value::Boolean(false));
        };
        check_fs(rt, caps::FsOp::Stat(path.clone().into()))?;
        Ok(Value::Boolean(std::path::Path::new(&path).exists()))
    });

    register_method_on_rooted_host(rt, fs, "statSync", |rt, args| {
        let after_first_turn = matches!(rt.global_get("globalThis"), Value::Object(global)
            if matches!(rt.object_get(global, "__cruft_event_loop_turn_started"), Value::Boolean(true)));
        if std::env::var_os("CRUFT_NODE_TRACE_SYNC_IO").is_some() && after_first_turn {
            eprintln!("WARNING: Detected use of sync API\n    at statSync");
        }
        let path = required_stat_path(rt, args, "statSync")?;
        let throw_if_no_entry = stat_throw_if_no_entry(rt, args, 1)?;
        let bigint = stat_bigint(rt, args, 1)?;
        check_fs(rt, caps::FsOp::Stat(path.clone().into()))?;
        match std::fs::metadata(&path) {
            Ok(md) => Ok(Value::Object(stat_object_opt(rt, &md, bigint))),
            Err(e) if !throw_if_no_entry && e.kind() == std::io::ErrorKind::NotFound => {
                Ok(Value::Undefined)
            }
            Err(e) => Err(fs_throw(rt, "stat", &path, e)),
        }
    });

    register_method_on_rooted_host(rt, fs, "lstatSync", |rt, args| {
        let path = required_stat_path(rt, args, "lstatSync")?;
        let throw_if_no_entry = stat_throw_if_no_entry(rt, args, 1)?;
        let bigint = stat_bigint(rt, args, 1)?;
        check_fs(rt, caps::FsOp::Stat(path.clone().into()))?;
        match std::fs::symlink_metadata(&path) {
            Ok(md) => Ok(Value::Object(stat_object_opt(rt, &md, bigint))),
            Err(e) if !throw_if_no_entry && e.kind() == std::io::ErrorKind::NotFound => {
                Ok(Value::Undefined)
            }
            Err(e) => Err(fs_throw(rt, "lstat", &path, e)),
        }
    });

    register_method_on_rooted_host(rt, fs, "readdirSync", |rt, args| {
        let path = required_stat_path(rt, args, "readdirSync")?;
        check_fs(rt, caps::FsOp::List(path.clone().into()))?;

        let (with_file_types, recursive) = match args.get(1) {
            Some(Value::Object(options)) => (
                matches!(
                    read_stream_option(rt, *options, "withFileTypes")?,
                    Value::Boolean(true)
                ),
                matches!(
                    read_stream_option(rt, *options, "recursive")?,
                    Value::Boolean(true)
                ),
            ),
            _ => (false, false),
        };
        match collect_readdir(std::path::Path::new(&path), recursive) {
            Ok(entries) => {
                let arr = rt.alloc_object(Object::new_array());
                for (i, (rel, parent, name, ft)) in entries.iter().enumerate() {
                    let val = if with_file_types {
                        Value::Object(dirent_object(rt, name, parent, Some(*ft)))
                    } else {
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            rel.clone(),
                        )))
                    };
                    rt.object_set(arr, i.to_string(), val);
                }
                rt.object_set(arr, "length".into(), Value::Number(entries.len() as f64));
                Ok(Value::Object(arr))
            }
            Err(e) => Err(fs_throw(rt, "scandir", &path, e)),
        }
    });

    register_method_on_rooted_host(rt, fs, "readdir", |rt, args| {
        let path = required_stat_path(rt, args, "readdir")?;
        check_fs(rt, caps::FsOp::List(path.clone().into()))?;
        let (with_file_types, recursive) = match args.get(1) {
            Some(Value::Object(options)) => (
                matches!(
                    read_stream_option(rt, *options, "withFileTypes")?,
                    Value::Boolean(true)
                ),
                matches!(
                    read_stream_option(rt, *options, "recursive")?,
                    Value::Boolean(true)
                ),
            ),
            _ => (false, false),
        };
        let p = new_promise(rt);
        let callback = trailing_callback(rt, args);
        let has_callback = callback.is_some();
        push_pending(
            rt,
            p,
            FsOp::ReadDir {
                path,
                with_file_types,
                recursive,
            },
            callback,
        );
        if has_callback {
            Ok(Value::Undefined)
        } else {
            Ok(Value::Object(p))
        }
    });

    register_method_on_rooted_host(rt, fs, "mkdirSync", |rt, args| {
        let path = required_stat_path(rt, args, "mkdirSync")?;
        check_fs(rt, caps::FsOp::Mkdir(path.clone().into()))?;
        let recursive = required_mkdir_recursive(rt, args)?;

        let decode_mode = |value: Value| match value {
            Value::Number(n) if n.is_finite() && n >= 0.0 => Some(n as u32),
            Value::String(mode) => u32::from_str_radix(mode.as_str(), 8).ok(),
            _ => None,
        };
        let mode: Option<u32> = match args.get(1) {
            Some(value @ (Value::Number(_) | Value::String(_))) => decode_mode(value.clone()),
            Some(Value::Object(id)) => decode_mode(read_stream_option(rt, *id, "mode")?),
            _ => None,
        }
        .map(|mode| mode & 0o777);

        let first_created = if recursive {
            let mut cur = std::path::Path::new(&path);
            let mut shallowest: Option<String> = None;
            while !cur.exists() {
                shallowest = Some(cur.to_string_lossy().to_string());
                match cur.parent() {
                    Some(par) if !par.as_os_str().is_empty() => cur = par,
                    _ => break,
                }
            }
            shallowest
        } else {
            None
        };
        let mut db = std::fs::DirBuilder::new();
        db.recursive(recursive);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            if let Some(m) = mode {
                db.mode(m);
            }
        }
        let _ = mode;
        let r = db.create(&path);
        match r {
            Ok(()) => Ok(match first_created {
                Some(p) => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(p))),
                None => Value::Undefined,
            }),
            Err(e) => Err(fs_throw(rt, "mkdir", &path, e)),
        }
    });

    register_method_on_rooted_host(rt, fs, "unlinkSync", |rt, args| {
        let path = required_stat_path(rt, args, "unlink")?;
        check_fs(rt, caps::FsOp::Remove(path.clone().into()))?;
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(Value::Undefined),
            Err(e) => Err(fs_throw(rt, "unlink", &path, e)),
        }
    });

    register_method_on_rooted_host(rt, fs, "readFile", |rt, args| {
        let encoding = arg_encoding(rt, args, 1);
        let p = new_promise(rt);
        let callback = trailing_callback(rt, args);
        let has_callback = callback.is_some();
        if has_callback {
            require_file_url_scheme(rt, args, 0)?;
        }

        if let Some(signal) = fs_option_abort_signal(rt, args, 1)? {
            if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
                let error = fs_abort_error(rt, rt.object_get(signal, "reason"));
                if has_callback {
                    let mut roots = vec![signal];
                    if let Some(Value::Object(callback)) = callback.as_ref() {
                        roots.push(*callback);
                    }
                    if let Value::Object(error_object) = &error {
                        roots.push(*error_object);
                    }
                    let callback = callback.clone();
                    rt.enqueue_host_phase_rooted(
                        HostEnqueuePhase::HostCompletionMacrotask,
                        "fs.readFile pre-abort callback",
                        roots,
                        move |rt| {
                            call_node_callback(rt, callback, vec![error], None)?;
                            Ok(())
                        },
                    );
                    return Ok(Value::Undefined);
                }
            }
        }

        if let Some(Value::Number(n)) = args.first() {
            push_pending(
                rt,
                p,
                FsOp::ReadFd {
                    fd: *n as i32,
                    encoding,
                    options: args.get(1).cloned(),
                },
                callback,
            );
        } else {
            let path = required_stat_path(rt, args, "readFile")?;
            push_pending(
                rt,
                p,
                FsOp::Read {
                    path,
                    encoding,
                    options: args.get(1).cloned(),
                },
                callback,
            );
        }
        if has_callback {
            Ok(Value::Undefined)
        } else {
            Ok(Value::Object(p))
        }
    });

    register_method_on_rooted_host(rt, fs, "writeFile", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Write(path.clone().into()))?;
        let encoding = arg_encoding(rt, args, 2);
        let data = match args.get(1) {
            Some(v) => value_to_bytes(rt, v, encoding.as_deref()),
            None => Vec::new(),
        };
        let (flag, mode) = match args.get(2) {
            Some(Value::Object(options)) => {
                let flag = match rt.object_get(*options, "flag") {
                    Value::String(value) => value.as_str().to_string(),
                    _ => "w".to_string(),
                };
                let mode = match rt.object_get(*options, "mode") {
                    Value::Number(value) if value.is_finite() && value >= 0.0 => Some(value as u32),
                    _ => None,
                };
                (flag, mode)
            }
            _ => ("w".to_string(), None),
        };
        let p = new_promise(rt);
        let callback = trailing_callback(rt, args);
        let has_callback = callback.is_some();
        push_pending(
            rt,
            p,
            FsOp::Write {
                path,
                data,
                flag,
                mode,
            },
            callback,
        );
        if has_callback {
            Ok(Value::Undefined)
        } else {
            Ok(Value::Object(p))
        }
    });

    register_method_on_rooted_host(rt, fs, "exists", |rt, args| {

        if trailing_callback(rt, args).is_none() {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"cb\" argument must be of type function",
            ));
        }

        let admitted = legacy_exists_path(rt, args).filter(|path| !path.contains('\0'));
        let Some(path) = admitted else {
            let callback = trailing_callback(rt, args).unwrap_or(Value::Undefined);
            rt.call_function(callback, Value::Undefined, vec![Value::Boolean(false)])?;
            return Ok(Value::Undefined);
        };
        check_fs(rt, caps::FsOp::Stat(path.clone().into()))?;
        let p = new_promise(rt);
        let callback = trailing_callback(rt, args);
        push_pending(rt, p, FsOp::Exists { path }, callback);
        Ok(Value::Undefined)
    });

    register_method_on_rooted_host(rt, fs, "stat", |rt, args| {
        if !args.last().is_some_and(|value| rt.is_callable(value)) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"cb\" argument must be of type function",
            ));
        }
        let signal = fs_option_abort_signal(rt, args, 1)?;
        let bigint = stat_bigint(rt, args, 1)?;
        let path = required_stat_path(rt, args, "stat")?;
        check_fs(rt, caps::FsOp::Stat(path.clone().into()))?;
        let result = match std::fs::metadata(&path) {
            Ok(md) => Ok(Value::Object(stat_object_opt(rt, &md, bigint))),
            Err(e) => {
                let t = fs_io_throw(rt, "stat", e);
                Err(fs_error_from_runtime(rt, t))
            }
        };
        Ok(dispatch_abortable_stat_result(rt, args, result, signal))
    });

    register_method_on_rooted_host(rt, fs, "lstat", |rt, args| {
        if !args.last().is_some_and(|value| rt.is_callable(value)) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"cb\" argument must be of type function",
            ));
        }
        let signal = fs_option_abort_signal(rt, args, 1)?;
        let bigint = stat_bigint(rt, args, 1)?;
        let path = required_stat_path(rt, args, "lstat")?;
        check_fs(rt, caps::FsOp::Stat(path.clone().into()))?;
        let result = match std::fs::symlink_metadata(&path) {
            Ok(md) => Ok(Value::Object(stat_object_opt(rt, &md, bigint))),
            Err(e) => {
                let t = fs_io_throw(rt, "lstat", e);
                Err(fs_error_from_runtime(rt, t))
            }
        };
        Ok(dispatch_abortable_stat_result(rt, args, result, signal))
    });

    trace_startup_snapshot_fs_install_phase("core_surface", &mut phase_start);
    let promises = new_object(rt);
    let _promises_root = rt.push_temporary_value_roots(&[Value::Object(promises)]);
    register_method(rt, promises, "stat", |rt, args| {
        let signal = match fs_option_abort_signal(rt, args, 1) {
            Ok(signal) => signal,
            Err(error) => {
                let error = fs_error_from_runtime(rt, error);
                return Ok(dispatch_abortable_stat_result(rt, args, Err(error), None));
            }
        };
        let path = arg_path_or_url(rt, args, 0);
        let throw_if_no_entry = stat_throw_if_no_entry(rt, args, 1)?;
        let bigint = stat_bigint(rt, args, 1)?;
        check_fs(rt, caps::FsOp::Stat(path.clone().into()))?;
        let result = match std::fs::metadata(&path) {
            Ok(md) => {
                let stat = stat_object_opt(rt, &md, bigint);
                Ok(Value::Object(stat))
            }
            Err(e) => {
                if !throw_if_no_entry && e.kind() == std::io::ErrorKind::NotFound {
                    return Ok(dispatch_abortable_stat_result(
                        rt,
                        args,
                        Ok(Value::Undefined),
                        signal,
                    ));
                }
                let reason = match fs_throw(rt, "stat", &path, e) {
                    RuntimeError::Thrown(value) => value,
                    other => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        format!("{other:?}"),
                    ))),
                };
                Err(reason)
            }
        };
        Ok(dispatch_abortable_stat_result(rt, args, result, signal))
    });
    register_method(rt, promises, "readFile", |rt, args| {

        if let Some(Value::Object(handle)) = args.first() {
            if matches!(
                rt.object_get(*handle, "__cruft_file_handle__"),
                Value::Boolean(true)
            ) {
                let read_file = rt.object_get(*handle, "readFile");
                return rt.call_function(
                    read_file,
                    Value::Object(*handle),
                    args.get(1..).unwrap_or_default().to_vec(),
                );
            }
        }
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Read(path.clone().into()))?;
        let read_options = args.get(1).cloned();
        let encoding = arg_encoding(rt, args, 1);
        let signal = fs_option_abort_signal(rt, args, 1)?;
        let promise = new_promise(rt);
        if let Some(signal) = signal {
            if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
                let reason = rt.object_get(signal, "reason");
                let error = fs_abort_error(rt, reason);
                reject_promise(rt, promise, error);
                return Ok(Value::Object(promise));
            }
        }
        if let Some(error) = fs_readfile_too_large(rt, &path) {
            let error = fs_error_from_runtime(rt, error);
            reject_promise(rt, promise, error);
            return Ok(Value::Object(promise));
        }
        let mut roots = vec![promise];
        if let Some(signal) = signal {
            roots.push(signal);
        }
        if let Some(Value::Object(options)) = &read_options {
            roots.push(*options);
        }

        let root_key = format!("fs.promises.readFile.path.worker.{promise:?}");
        rt.retain_host_roots(
            root_key.clone(),
            roots.iter().copied().map(Value::Object).collect(),
        );
        let inbox = rt.host_completion_inbox_handle();
        let wake = rt.agent_wake_handle();
        let completion_options = match read_options {
            Some(Value::Object(options)) => Some(options),
            _ => None,
        };
        let worker_path = path.clone();
        submit_fs_worker(Box::new(move || {
            let outcome = read_path_on_worker(&worker_path);
            let _ = Runtime::enqueue_host_completion_to(
                &inbox,
                Box::new(move |rt| {
                    if let Some(signal) = signal {
                        if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
                            let reason = rt.object_get(signal, "reason");
                            let error = fs_abort_error(rt, reason);
                            reject_promise(rt, promise, error);
                            rt.release_host_roots(&root_key);
                            return;
                        }
                    }
                    match outcome {
                        PathReadWorkerOutcome::Bytes(bytes) => {
                            let options = completion_options.map(Value::Object);
                            let result = match options.as_ref() {
                                Some(options) => readfile_value_with_caller_buffer(
                                    rt,
                                    &bytes,
                                    Some(options),
                                    encoding.as_deref(),
                                ),
                                None => Ok(bytes_to_value_owned(rt, bytes, encoding.as_deref())),
                            };
                            match result {
                                Ok(value) => resolve_promise(rt, promise, value),
                                Err(error) => {
                                    let error = fs_error_from_runtime(rt, error);
                                    reject_promise(rt, promise, error);
                                }
                            }
                        }
                        PathReadWorkerOutcome::Read(error) => {
                            let error = fs_io_throw(rt, "read", error);
                            let error = fs_error_from_runtime(rt, error);
                            reject_promise(rt, promise, error);
                        }
                        PathReadWorkerOutcome::Open(error) => {
                            let error = fs_throw(rt, "open", &path, error);
                            let error = fs_error_from_runtime(rt, error);
                            reject_promise(rt, promise, error);
                        }
                    }
                    rt.release_host_roots(&root_key);
                }),
            );
            let (lock, cv) = &*wake;
            if let Ok(mut generation) = lock.lock() {
                *generation = generation.wrapping_add(1);
                cv.notify_all();
            }
        }));
        Ok(Value::Object(promise))
    });

    register_method(rt, promises, "readdir", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::List(path.clone().into()))?;
        let p = new_promise(rt);
        let (with_file_types, recursive) = match args.get(1) {
            Some(Value::Object(options)) => (
                matches!(
                    read_stream_option(rt, *options, "withFileTypes")?,
                    Value::Boolean(true)
                ),
                matches!(
                    read_stream_option(rt, *options, "recursive")?,
                    Value::Boolean(true)
                ),
            ),
            _ => (false, false),
        };
        match collect_readdir(std::path::Path::new(&path), recursive) {
            Ok(entries) => {
                let arr = rt.alloc_object(Object::new_array());
                for (i, (rel, parent, name, ft)) in entries.iter().enumerate() {
                    let val = if with_file_types {
                        Value::Object(dirent_object(rt, name, parent, Some(*ft)))
                    } else {
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            rel.clone(),
                        )))
                    };
                    rt.object_set(arr, i.to_string(), val);
                }
                rt.object_set(arr, "length".into(), Value::Number(entries.len() as f64));
                resolve_promise(rt, p, Value::Object(arr));
            }
            Err(e) => {
                let reason = match fs_throw(rt, "scandir", &path, e) {
                    RuntimeError::Thrown(value) => value,
                    other => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        format!("{other:?}"),
                    ))),
                };
                reject_promise(rt, p, reason);
            }
        }
        Ok(Value::Object(p))
    });
    register_method(rt, promises, "writeFile", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Write(path.clone().into()))?;
        let encoding = arg_encoding(rt, args, 2);
        let signal = fs_option_abort_signal(rt, args, 2)?;
        let promise = new_promise(rt);
        let _promise_root = rt.push_temporary_value_roots(&[Value::Object(promise)]);
        if let Some(signal) = signal {
            if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
                let error = fs_abort_error(rt, rt.object_get(signal, "reason"));
                reject_promise(rt, promise, error);
                return Ok(Value::Object(promise));
            }
        }
        let data = promises_write_file_bytes(rt, args.get(1), encoding.as_deref())?;
        let mut roots = vec![promise];
        if let Some(signal) = signal {
            roots.push(signal);
        }
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "fs.promises.writeFile completion",
            roots,
            move |rt| {
                if let Some(signal) = signal {
                    if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
                        let error = fs_abort_error(rt, rt.object_get(signal, "reason"));
                        reject_promise(rt, promise, error);
                        return Ok(());
                    }
                }
                match std::fs::write(&path, &data) {
                    Ok(()) => resolve_promise(rt, promise, Value::Undefined),
                    Err(error) => {
                        let error = fs_io_throw(rt, "open", error);
                        let error = fs_error_from_runtime(rt, error);
                        reject_promise(rt, promise, error);
                    }
                }
                Ok(())
            },
        );
        Ok(Value::Object(promise))
    });
    register_method(rt, promises, "access", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Stat(path.clone().into()))?;
        if std::path::Path::new(&path).exists() {
            Ok(Value::Undefined)
        } else {
            Err(RuntimeError::Thrown(fs_error_object(
                rt,
                "ENOENT",
                &format!("ENOENT: no such file or directory, access '{path}'"),
            )))
        }
    });
    register_method(rt, promises, "mkdir", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Mkdir(path.clone().into()))?;
        match std::fs::create_dir_all(&path) {
            Ok(()) => Ok(Value::Undefined),
            Err(e) => Err(fs_io_throw(rt, "mkdir", e)),
        }
    });
    register_method(rt, promises, "unlink", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Remove(path.clone().into()))?;
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(Value::Undefined),
            Err(e) => Err(fs_io_throw(rt, "unlink", e)),
        }
    });
    register_method(rt, promises, "appendFile", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Write(path.clone().into()))?;
        let enc = arg_encoding(rt, args, 2);
        let data =
            required_fs_write_data_bytes(rt, args.get(1), enc.as_deref(), "data", "appendFile")?;
        let mut f = match std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            Ok(f) => f,
            Err(e) => return Err(fs_io_throw(rt, "open", e)),
        };
        if let Err(e) = std::io::Write::write_all(&mut f, &data) {
            return Err(fs_io_throw(rt, "open", e));
        }
        Ok(Value::Undefined)
    });
    register_method(rt, promises, "copyFile", |rt, args| {
        let (src, dst, flags) = required_copy_file_args(rt, args)?;
        check_fs(rt, caps::FsOp::Read(src.clone().into()))?;
        check_fs(rt, caps::FsOp::Write(dst.clone().into()))?;
        if !std::path::Path::new(&src).exists() {
            return Err(fs_two_path_throw(
                rt,
                "copyfile",
                &src,
                &dst,
                std::io::Error::from(std::io::ErrorKind::NotFound),
            ));
        }
        if flags & 1 != 0 && std::path::Path::new(&dst).exists() {
            return Err(fs_two_path_throw(
                rt,
                "copyfile",
                &src,
                &dst,
                std::io::Error::from(std::io::ErrorKind::AlreadyExists),
            ));
        }
        if std::fs::metadata(&src).map(|m| m.is_dir()).unwrap_or(false) {
            let dst_parent_missing = std::path::Path::new(&dst)
                .parent()
                .map(|par| !par.as_os_str().is_empty() && !par.exists())
                .unwrap_or(false);
            if dst_parent_missing {
                return Err(RuntimeError::Thrown(fs_error_object(
                    rt,
                    "ENOENT",
                    &format!("ENOENT: no such file or directory, copyfile '{src}' -> '{dst}'"),
                )));
            }
            return Err(RuntimeError::Thrown(fs_error_object(
                rt,
                "EISDIR",
                &format!("EISDIR: illegal operation on a directory, copyfile '{src}' -> '{dst}'"),
            )));
        }
        match std::fs::copy(&src, &dst) {
            Ok(_) => Ok(Value::Undefined),
            Err(e) => Err(fs_io_throw(rt, "copyfile", e)),
        }
    });
    register_method(rt, promises, "rename", |rt, args| {
        let src = required_link_path(rt, args, 0, "oldPath")?;
        let dst = required_link_path(rt, args, 1, "newPath")?;
        check_fs(rt, caps::FsOp::Write(src.clone().into()))?;
        check_fs(rt, caps::FsOp::Write(dst.clone().into()))?;
        match std::fs::rename(&src, &dst) {
            Ok(()) => Ok(Value::Undefined),
            Err(e) => Err(fs_io_throw(rt, "rename", e)),
        }
    });
    register_method(rt, promises, "rm", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Remove(path.clone().into()))?;
        let (recursive, force) = match args.get(1) {
            Some(Value::Object(id)) => (
                matches!(
                    read_stream_option(rt, *id, "recursive")?,
                    Value::Boolean(true)
                ),
                matches!(read_stream_option(rt, *id, "force")?, Value::Boolean(true)),
            ),
            _ => (false, false),
        };
        let md = std::fs::symlink_metadata(&path);
        let res = match md {
            Ok(m) if m.is_dir() => {
                if recursive {
                    std::fs::remove_dir_all(&path)
                } else {
                    return Err(rm_directory_error(rt, &path));
                }
            }
            Ok(_) => std::fs::remove_file(&path),
            Err(e) => {
                if force {
                    return Ok(Value::Undefined);
                } else {
                    return Err(fs_throw(rt, "lstat", &path, e));
                }
            }
        };
        match res {
            Ok(()) => Ok(Value::Undefined),
            Err(_) if force => Ok(Value::Undefined),
            Err(e) => Err(fs_throw(rt, "rm", &path, e)),
        }
    });
    register_method(rt, promises, "readlink", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Read(path.clone().into()))?;
        match std::fs::read_link(&path) {
            Ok(t) => Ok(Value::String(Rc::new(
                rusty_js_runtime::value::JsString::from(t.to_string_lossy().into_owned()),
            ))),
            Err(e) => Err(fs_io_throw(rt, "readlink", e)),
        }
    });
    register_method(rt, promises, "realpath", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Read(path.clone().into()))?;
        let p = new_promise(rt);
        match std::fs::canonicalize(&path) {
            Ok(t) => {
                resolve_promise(
                    rt,
                    p,
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        t.to_string_lossy().into_owned(),
                    ))),
                );
            }
            Err(e) => {
                let reason = match fs_throw(rt, "realpath", &path, e) {
                    RuntimeError::Thrown(value) => value,
                    other => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        format!("{other:?}"),
                    ))),
                };
                reject_promise(rt, p, reason);
            }
        }
        Ok(Value::Object(p))
    });
    register_method(rt, promises, "lstat", |rt, args| {
        let signal = match fs_option_abort_signal(rt, args, 1) {
            Ok(signal) => signal,
            Err(error) => {
                let error = fs_error_from_runtime(rt, error);
                return Ok(dispatch_abortable_stat_result(rt, args, Err(error), None));
            }
        };
        let path = arg_path_or_url(rt, args, 0);
        let bigint = stat_bigint(rt, args, 1)?;
        check_fs(rt, caps::FsOp::Stat(path.clone().into()))?;
        let result = match std::fs::symlink_metadata(&path) {
            Ok(md) => {
                let stat = stat_object_opt(rt, &md, bigint);
                Ok(Value::Object(stat))
            }
            Err(e) => {
                let reason = match fs_throw(rt, "lstat", &path, e) {
                    RuntimeError::Thrown(value) => value,
                    other => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        format!("{other:?}"),
                    ))),
                };
                Err(reason)
            }
        };
        Ok(dispatch_abortable_stat_result(rt, args, result, signal))
    });
    register_method(rt, promises, "mkdtemp", |rt, args| {
        let prefix = arg_string(args, 0);
        check_fs(rt, caps::FsOp::Mkdir(prefix.clone().into()))?;
        use std::sync::atomic::{AtomicU64, Ordering};
        static CTR: AtomicU64 = AtomicU64::new(0);
        let mut last: Option<std::io::Error> = None;
        for _ in 0..256 {
            let n = CTR.fetch_add(1, Ordering::Relaxed);

            let cand = format!("{prefix}{}", mkdtemp_suffix(n));
            match std::fs::create_dir(&cand) {
                Ok(()) => {
                    return Ok(Value::String(Rc::new(
                        rusty_js_runtime::value::JsString::from(cand),
                    )))
                }
                Err(e) => last = Some(e),
            }
        }
        Err(fs_io_throw(
            rt,
            "mkdtemp",
            last.unwrap_or_else(|| std::io::Error::other("mkdtemp")),
        ))
    });
    rt.object_set(fs, "promises".into(), Value::Object(promises));
    trace_startup_snapshot_fs_install_phase("promise_surface", &mut phase_start);

    let create_read_stream = make_callable(rt, "createReadStream", |rt, args| {
        validate_stream_windows_handle_options(rt, args.get(1))?;
        let fd_backed = matches!(args.first(), Some(Value::Null))
            && match args.get(1) {
                Some(Value::Object(options)) => match read_stream_option(rt, *options, "fd")? {
                    Value::Number(n) if n.is_finite() && n.fract() == 0.0 && n >= 0.0 => true,
                    Value::Object(handle) => matches!(
                        rt.object_get(handle, "__cruft_file_handle__"),
                        Value::Boolean(true)
                    ),
                    _ => false,
                },
                _ => false,
            };
        let path = if fd_backed {
            String::new()
        } else {
            required_stat_path(rt, args, "createReadStream")?
        };
        if !fd_backed {
            check_fs(rt, caps::FsOp::Read(path.clone().into()))?;
        }
        Ok(Value::Object(make_read_stream(
            rt,
            path,
            args.get(1).cloned(),
        )?))
    });
    rt.object_set(
        fs,
        "createReadStream".into(),
        Value::Object(create_read_stream),
    );
    let create_write_stream = make_callable(rt, "createWriteStream", |rt, args| {
        validate_stream_windows_handle_options(rt, args.get(1))?;
        let fd_backed = matches!(args.first(), Some(Value::Null))
            && match args.get(1) {
                Some(Value::Object(options)) => match read_stream_option(rt, *options, "fd")? {
                    Value::Number(n) => n.is_finite() && n.fract() == 0.0 && n >= 0.0,
                    Value::Object(handle) => {
                        matches!(
                            rt.object_get(handle, "__cruft_file_handle__"),
                            Value::Boolean(true)
                        ) && !matches!(
                            rt.object_get(handle, "__cruft_filehandle_closed"),
                            Value::Boolean(true)
                        )
                    }
                    _ => false,
                },
                _ => false,
            };
        let path = if fd_backed {
            None
        } else {
            Some(required_stat_path(rt, args, "createWriteStream")?)
        };
        if let Some(path) = &path {
            check_fs(rt, caps::FsOp::Write(path.clone().into()))?;
        }
        Ok(Value::Object(make_write_stream(
            rt,
            path,
            args.get(1).cloned(),
        )?))
    });
    rt.object_set(
        fs,
        "createWriteStream".into(),
        Value::Object(create_write_stream),
    );

    trace_startup_snapshot_fs_install_phase("stream_surface", &mut phase_start);

    for (name, global_key) in [
        ("ReadStream", "__cruft_fs_readstream_proto"),
        ("WriteStream", "__cruft_fs_writestream_proto"),
    ] {
        let proto = new_object(rt);
        let auto_close_getter = make_callable(rt, "get autoClose", |rt, _args| {
            let Value::Object(this) = rt.current_this() else {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_THIS",
                    "Value of \"this\" must be of type ReadStream or WriteStream",
                ));
            };
            if !matches!(
                rt.object_get(this, "__cruft_fs_stream_instance"),
                Value::Boolean(true)
            ) {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_THIS",
                    "Value of \"this\" must be of type ReadStream or WriteStream",
                ));
            }
            Ok(rt.object_get(this, "autoClose"))
        });
        rt.obj_mut(proto).dict_mut().insert(
            PropertyKey::String("autoClose".into()),
            PropertyDescriptor {
                value: Value::Undefined,
                writable: false,
                enumerable: false,
                configurable: true,
                getter: Some(Value::Object(auto_close_getter)),
                setter: None,
            },
        );
        let ctor = make_callable(rt, name, |_rt, _a| {
            Err(RuntimeError::TypeError(
                "fs stream constructors are created via createReadStream/createWriteStream".into(),
            ))
        });
        rt.set_own_frozen_property(ctor, "prototype".into(), Value::Object(proto));
        rt.obj_mut(proto)
            .set_own_internal("constructor".into(), Value::Object(ctor));
        rt.object_set(fs, name.into(), Value::Object(ctor));
        rt.define_global_property(global_key, Value::Object(proto));
    }

    let utf8_stream = make_callable(rt, "Utf8Stream", |rt, args| {
        Ok(Value::Object(make_utf8_stream(rt, args.first().cloned())?))
    });
    rt.object_set(fs, "Utf8Stream".into(), Value::Object(utf8_stream));

    for stub in &[
        "lchmod", "lchown",

        "readv", "writev",
    ] {
        let nm: &'static str = stub;
        let cb = make_callable(rt, nm, move |_rt, _args| {
            Err(RuntimeError::TypeError(format!(
                "fs.{} is not yet implemented in cruft host-v2",
                nm
            )))
        });
        rt.object_set(fs, (*stub).into(), Value::Object(cb));
    }

    let chown_async_worker = rt.object_get(fs, "chown");
    register_method_on_rooted_host(rt, fs, "chown", move |rt, args| {
        required_chown_path(rt, args, "chown")?;
        let _ = required_chown_id(rt, args.get(1), "uid")?;
        let _ = required_chown_id(rt, args.get(2), "gid")?;
        rt.call_function(chown_async_worker.clone(), Value::Object(fs), args.to_vec())
    });

    let realpath = make_callable(rt, "realpath", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        let encoding = arg_encoding(rt, args, 1);
        check_fs(rt, caps::FsOp::Read(path.clone().into()))?;
        let Some(callback) = trailing_callback(rt, args) else {
            return Err(RuntimeError::TypeError(
                "The \"cb\" argument must be of type function".to_string(),
            ));
        };
        let result = match canonicalize_realpath(&path) {
            Ok(t) => Ok(bytes_to_value(
                rt,
                t.to_string_lossy().as_bytes(),
                encoding.as_deref().or(Some("utf8")),
            )),
            Err(e) => {
                let thrown = fs_io_throw(rt, "realpath", e);
                Err(fs_error_from_runtime(rt, thrown))
            }
        };
        let cb_args = match result {
            Ok(v) => vec![Value::Null, v],
            Err(e) => vec![e],
        };
        let roots = crate::timer::roots_for_callback(&callback, &cb_args);
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "fs.realpath callback",
            roots,
            move |rt| {
                crate::host_callback::deliver_user_callback(
                    rt,
                    callback,
                    Value::Undefined,
                    cb_args,
                    None,
                )?;
                Ok(())
            },
        );
        Ok(Value::Undefined)
    });
    let realpath_native = make_callable(rt, "realpath", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        let encoding = arg_encoding(rt, args, 1);
        check_fs(rt, caps::FsOp::Read(path.clone().into()))?;
        let Some(callback) = trailing_callback(rt, args) else {
            return Err(RuntimeError::TypeError(
                "The \"cb\" argument must be of type function".to_string(),
            ));
        };
        let result = match canonicalize_realpath(&path) {
            Ok(t) => Ok(bytes_to_value(
                rt,
                t.to_string_lossy().as_bytes(),
                encoding.as_deref().or(Some("utf8")),
            )),
            Err(e) => {
                let thrown = fs_io_throw(rt, "realpath", e);
                Err(fs_error_from_runtime(rt, thrown))
            }
        };
        let cb_args = match result {
            Ok(v) => vec![Value::Null, v],
            Err(e) => vec![e],
        };
        let roots = crate::timer::roots_for_callback(&callback, &cb_args);
        rt.enqueue_host_phase_rooted(
            HostEnqueuePhase::HostCompletionMacrotask,
            "fs.realpath.native callback",
            roots,
            move |rt| {
                crate::host_callback::deliver_user_callback_swallowing(
                    rt,
                    callback,
                    Value::Undefined,
                    cb_args,
                    "Node swallows a throw from fs.realpath.native's callback (oracle-verified, v26.3.0)",
                );
                Ok(())
            },
        );
        Ok(Value::Undefined)
    });
    rt.object_set(realpath, "native".into(), Value::Object(realpath_native));
    rt.define_global_property("__cruft_fs_realpath_native", Value::Object(realpath_native));
    rt.object_set(fs, "realpath".into(), Value::Object(realpath));

    let realpath_sync = make_callable(rt, "realpathSync", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        let encoding = arg_encoding(rt, args, 1);

        canonicalize_realpath(&path)
            .map(|t| {
                bytes_to_value(
                    rt,
                    t.to_string_lossy().as_bytes(),
                    encoding.as_deref().or(Some("utf8")),
                )
            })
            .map_err(|e| {
                if io_err_code(&e) == "ENOENT" {
                    let missing = realpath_first_missing(&path);
                    fs_throw(rt, "lstat", &missing, e)
                } else {
                    fs_throw(rt, "lstat", &path, e)
                }
            })
    });
    let realpath_sync_native = make_callable(rt, "realpathSync", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        let encoding = arg_encoding(rt, args, 1);
        check_fs(rt, caps::FsOp::Read(path.clone().into()))?;
        canonicalize_realpath(&path)
            .map(|t| {
                bytes_to_value(
                    rt,
                    t.to_string_lossy().as_bytes(),
                    encoding.as_deref().or(Some("utf8")),
                )
            })
            .map_err(|e| fs_throw(rt, "realpath", &path, e))
    });
    rt.object_set(
        realpath_sync,
        "native".into(),
        Value::Object(realpath_sync_native),
    );
    rt.define_global_property(
        "__cruft_fs_realpath_sync_native",
        Value::Object(realpath_sync_native),
    );
    rt.object_set(fs, "realpathSync".into(), Value::Object(realpath_sync));

    let constants = new_object(rt);
    rt.set_object_prototype_internal(constants, None);
    let consts: &[(&str, f64)] = &[
        ("F_OK", 0.0),
        ("R_OK", 4.0),
        ("W_OK", 2.0),
        ("X_OK", 1.0),
        ("O_RDONLY", 0.0),
        ("O_WRONLY", 1.0),
        ("O_RDWR", 2.0),
        ("O_CREAT", 64.0),
        ("O_EXCL", 128.0),
        ("O_NOCTTY", 256.0),
        ("O_TRUNC", 512.0),
        ("O_APPEND", 1024.0),
        ("O_DIRECTORY", 65536.0),
        ("O_NOFOLLOW", 131072.0),
        ("O_SYNC", 1052672.0),
        ("O_DSYNC", 4096.0),

        ("O_NONBLOCK", 2048.0),
        ("O_DIRECT", 16384.0),
        ("O_NOATIME", 262144.0),
        ("S_IFMT", 61440.0),
        ("S_IFREG", 32768.0),
        ("S_IFDIR", 16384.0),
        ("S_IFCHR", 8192.0),
        ("S_IFBLK", 24576.0),
        ("S_IFIFO", 4096.0),
        ("S_IFLNK", 40960.0),
        ("S_IFSOCK", 49152.0),
        ("S_IRWXU", 448.0),
        ("S_IRUSR", 256.0),
        ("S_IWUSR", 128.0),
        ("S_IXUSR", 64.0),
        ("S_IRWXG", 56.0),
        ("S_IRGRP", 32.0),
        ("S_IWGRP", 16.0),
        ("S_IXGRP", 8.0),
        ("S_IRWXO", 7.0),
        ("S_IROTH", 4.0),
        ("S_IWOTH", 2.0),
        ("S_IXOTH", 1.0),
        ("COPYFILE_EXCL", 1.0),
        ("COPYFILE_FICLONE", 2.0),
        ("COPYFILE_FICLONE_FORCE", 4.0),

        ("UV_FS_COPYFILE_EXCL", 1.0),
        ("UV_FS_COPYFILE_FICLONE", 2.0),
        ("UV_FS_COPYFILE_FICLONE_FORCE", 4.0),
        ("UV_FS_SYMLINK_DIR", 1.0),
        ("UV_FS_SYMLINK_JUNCTION", 2.0),
        ("UV_FS_O_FILEMAP", 0.0),
        ("UV_DIRENT_UNKNOWN", 0.0),
        ("UV_DIRENT_FILE", 1.0),
        ("UV_DIRENT_DIR", 2.0),
        ("UV_DIRENT_LINK", 3.0),

        ("UV_DIRENT_FIFO", 4.0),
        ("UV_DIRENT_SOCKET", 5.0),
        ("UV_DIRENT_CHAR", 6.0),
        ("UV_DIRENT_BLOCK", 7.0),
    ];
    for (name, val) in consts {
        rt.object_set(constants, (*name).into(), Value::Number(*val));
    }

    #[cfg(target_os = "macos")]
    {
        let _ = rt.delete_own_via(
            &Value::Object(constants),
            &Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                "O_NOATIME",
            ))),
        );
    }
    rt.object_set(fs, "constants".into(), Value::Object(constants));
    trace_startup_snapshot_fs_install_phase("shape_and_realpath", &mut phase_start);

    register_method_on_rooted_host(rt, fs, "accessSync", |rt, args| {

        let path = required_stat_path(rt, args, "access")?;
        check_fs(rt, caps::FsOp::Stat(path.clone().into()))?;
        let mode = required_access_mode(rt, args)?;
        match std::fs::metadata(&path) {
            Ok(md) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let perms = md.permissions().mode();

                    let need_r = mode & 4 != 0;
                    let need_w = mode & 2 != 0;
                    let need_x = mode & 1 != 0;
                    if need_r && perms & 0o400 == 0 {
                        return Err(RuntimeError::Thrown(fs_error_object_full(
                            rt,
                            "EACCES",
                            &format!("EACCES: permission denied, access '{path}'"),
                            Some("access"),
                            Some(&path),
                        )));
                    }
                    if need_w && perms & 0o200 == 0 {
                        return Err(RuntimeError::Thrown(fs_error_object_full(
                            rt,
                            "EACCES",
                            &format!("EACCES: permission denied, access '{path}'"),
                            Some("access"),
                            Some(&path),
                        )));
                    }
                    if need_x && perms & 0o100 == 0 {
                        return Err(RuntimeError::Thrown(fs_error_object_full(
                            rt,
                            "EACCES",
                            &format!("EACCES: permission denied, access '{path}'"),
                            Some("access"),
                            Some(&path),
                        )));
                    }
                }
                let _ = rt;
                Ok(Value::Undefined)
            }
            Err(e) => Err(fs_throw(rt, "access", &path, e)),
        }
    });

    register_method_on_rooted_host(rt, fs, "appendFileSync", move |rt, args| {
        use std::io::Write;
        let encoding = arg_encoding(rt, args, 2);

        if let Some(Value::Number(n)) = args.first() {
            let fd = *n as i32;
            let data = required_fs_write_data_bytes(
                rt,
                args.get(1),
                encoding.as_deref(),
                "data",
                "appendFile",
            )?;
            let res = match rt.node_fs_fd_get_mut(fd) {
                Some(file) => file.lock().unwrap().write_all(&data),
                None => {
                    return Err(RuntimeError::Thrown(fs_error_object_full(
                        rt,
                        "EBADF",
                        "EBADF: bad file descriptor, write",
                        Some("write"),
                        None,
                    )));
                }
            };
            return match res {
                Ok(()) => Ok(Value::Undefined),
                Err(e) => Err(fs_io_throw(rt, "write", e)),
            };
        }
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Write(path.clone().into()))?;
        let data = required_fs_write_data_bytes(
            rt,
            args.get(1),
            encoding.as_deref(),
            "data",
            "appendFile",
        )?;

        let mode = match args.get(2) {
            Some(Value::Object(id)) => match rt.object_get(*id, "mode") {
                Value::Number(n) if n.is_finite() && n >= 0.0 => Some(n as u32),
                _ => None,
            },
            _ => None,
        };
        let _ = path;
        let open = rt.object_get(fs, "openSync");
        let fd = rt.call_function(
            open,
            Value::Object(fs),
            vec![
                args[0].clone(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from("a"))),
                mode.map(|mode| Value::Number(mode as f64))
                    .unwrap_or(Value::Undefined),
            ],
        )?;
        let write = rt.object_get(fs, "writeSync");
        let close = rt.object_get(fs, "closeSync");
        let data_value = crate::node_stubs::intrinsic_buffer_from_bytes(rt, &data);
        let write_result = rt.call_function(write, Value::Object(fs), vec![fd.clone(), data_value]);
        let close_result = rt.call_function(close, Value::Object(fs), vec![fd]);
        write_result?;
        close_result
    });

    register_method_on_rooted_host(rt, fs, "copyFileSync", |rt, args| {
        let (src, dst, flags) = required_copy_file_args(rt, args)?;
        check_fs(rt, caps::FsOp::Read(src.clone().into()))?;
        check_fs(rt, caps::FsOp::Write(dst.clone().into()))?;
        if !std::path::Path::new(&src).exists() {
            return Err(fs_two_path_throw(
                rt,
                "copyfile",
                &src,
                &dst,
                std::io::Error::from(std::io::ErrorKind::NotFound),
            ));
        }
        if flags & 1 != 0 && std::path::Path::new(&dst).exists() {
            return Err(fs_two_path_throw(
                rt,
                "copyfile",
                &src,
                &dst,
                std::io::Error::from(std::io::ErrorKind::AlreadyExists),
            ));
        }

        if std::fs::metadata(&src).map(|m| m.is_dir()).unwrap_or(false) {
            let dst_parent_missing = std::path::Path::new(&dst)
                .parent()
                .map(|par| !par.as_os_str().is_empty() && !par.exists())
                .unwrap_or(false);
            if dst_parent_missing {
                return Err(RuntimeError::Thrown(fs_error_object(
                    rt,
                    "ENOENT",
                    &format!("ENOENT: no such file or directory, copyfile '{src}' -> '{dst}'"),
                )));
            }
            return Err(RuntimeError::Thrown(fs_error_object(
                rt,
                "EISDIR",
                &format!("EISDIR: illegal operation on a directory, copyfile '{src}' -> '{dst}'"),
            )));
        }
        match std::fs::copy(&src, &dst) {
            Ok(_) => Ok(Value::Undefined),
            Err(e) => Err(fs_throw(rt, "copyfile", &src, e)),
        }
    });

    register_method_on_rooted_host(rt, fs, "cpSync", |rt, args| {
        let src = arg_path_or_url(rt, args, 0);
        let dst = arg_path_or_url(rt, args, 1);
        check_fs(rt, caps::FsOp::Read(src.clone().into()))?;
        check_fs(rt, caps::FsOp::Write(dst.clone().into()))?;
        let options = required_cp_options(rt, args)?;
        if options.recursive {
            reject_cp_destination_inside_source(rt, &src, &dst)?;
            reject_cp_cross_tree_symlinks(rt, &src, &dst)?;
        }

        if options.recursive
            && !options.force
            && options.error_on_exist
            && std::fs::symlink_metadata(&src)
                .map(|metadata| metadata.is_dir())
                .unwrap_or(false)
            && std::fs::symlink_metadata(&dst).is_ok()
        {
            return Err(RuntimeError::Thrown(fs_error_object_full(
                rt,
                "ERR_FS_CP_EEXIST",
                "File already exists",
                Some("cp"),
                Some(&dst),
            )));
        }

        cp_walk(
            rt,
            std::path::Path::new(&src),
            std::path::Path::new(&dst),
            options.recursive,
            options.filter.as_ref(),
            options.force,
            options.error_on_exist,
            options.dereference,
            options.verbatim_symlinks,
            options.preserve_timestamps,
        )?;
        Ok(Value::Undefined)
    });

    register_method_on_rooted_host(rt, fs, "linkSync", |rt, args| {
        let src = required_link_path(rt, args, 0, "existingPath")?;
        let dst = required_link_path(rt, args, 1, "newPath")?;
        check_fs(rt, caps::FsOp::Read(src.clone().into()))?;
        check_fs(rt, caps::FsOp::Write(dst.clone().into()))?;
        std::fs::hard_link(&src, &dst)
            .map(|_| Value::Undefined)
            .map_err(|e| fs_two_path_throw(rt, "link", &src, &dst, e))
    });

    register_method_on_rooted_host(rt, fs, "readlinkSync", |rt, args| {
        let path = required_stat_path(rt, args, "readlink")?;
        check_fs(rt, caps::FsOp::Read(path.clone().into()))?;
        match std::fs::read_link(&path) {
            Ok(p) => Ok(Value::String(Rc::new(
                rusty_js_runtime::value::JsString::from(p.to_string_lossy().into_owned()),
            ))),
            Err(e) => Err(fs_throw(rt, "readlink", &path, e)),
        }
    });

    register_method_on_rooted_host(rt, fs, "renameSync", |rt, args| {
        let src = required_link_path(rt, args, 0, "oldPath")?;
        let dst = required_link_path(rt, args, 1, "newPath")?;
        check_fs(rt, caps::FsOp::Read(src.clone().into()))?;
        check_fs(rt, caps::FsOp::Write(src.clone().into()))?;
        check_fs(rt, caps::FsOp::Write(dst.clone().into()))?;
        match std::fs::rename(&src, &dst) {
            Ok(_) => Ok(Value::Undefined),
            Err(e) => Err(fs_two_path_throw(rt, "rename", &src, &dst, e)),
        }
    });

    register_method_on_rooted_host(rt, fs, "rmSync", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Remove(path.clone().into()))?;
        let (recursive, force) = match args.get(1) {
            Some(Value::Object(id)) => (
                matches!(
                    read_stream_option(rt, *id, "recursive")?,
                    Value::Boolean(true)
                ),
                matches!(read_stream_option(rt, *id, "force")?, Value::Boolean(true)),
            ),
            _ => (false, false),
        };
        let p = std::path::Path::new(&path);
        let r = if p.is_dir() {
            if recursive {
                std::fs::remove_dir_all(&path)
            } else {
                return Err(rm_directory_error(rt, &path));
            }
        } else {
            std::fs::remove_file(&path)
        };
        match r {
            Ok(()) => Ok(Value::Undefined),
            Err(e) if force && e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Undefined),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(fs_throw(rt, "lstat", &path, e))
            }
            Err(e) => Err(fs_throw(rt, "rm", &path, e)),
        }
    });

    register_method_on_rooted_host(rt, fs, "rmdirSync", |rt, args| {
        let path = required_stat_path(rt, args, "rmdir")?;
        let recursive = match args.get(1) {
            Some(Value::Object(id)) => {
                matches!(
                    read_stream_option(rt, *id, "recursive")?,
                    Value::Boolean(true)
                )
            }
            _ => false,
        };
        if recursive {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_VALUE",
                "The property 'options.recursive' is no longer supported. Received true",
            ));
        }
        check_fs(rt, caps::FsOp::Remove(path.clone().into()))?;
        let r = std::fs::remove_dir(&path);
        r.map(|_| Value::Undefined)
            .map_err(|e| fs_throw(rt, "rmdir", &path, e))
    });

    register_method_on_rooted_host(rt, fs, "symlinkSync", |rt, args| {
        let (target, link) = required_symlink_args(rt, args)?;
        check_symlink_permissions(rt)?;
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&target, &link)
                .map(|_| Value::Undefined)
                .map_err(|e| fs_two_path_throw(rt, "symlink", &target, &link, e))
        }
        #[cfg(windows)]
        {

            use std::os::windows::fs::{symlink_dir, symlink_file};
            let link_type = arg_string(args, 2);
            let want_dir = match link_type.as_str() {
                "dir" | "junction" => true,
                "file" => false,
                _ => std::path::Path::new(&target).is_dir(),
            };
            let res = if want_dir {
                symlink_dir(&target, &link)
            } else {
                symlink_file(&target, &link)
            };
            res.map(|_| Value::Undefined)
                .map_err(|e| fs_two_path_throw(rt, "symlink", &target, &link, e))
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = (target, link);
            Err(RuntimeError::TypeError(
                "symlinkSync: unsupported on this platform".into(),
            ))
        }
    });

    register_method_on_rooted_host(rt, fs, "truncateSync", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Write(path.clone().into()))?;
        let len = required_truncate_len(rt, args.get(1))?;
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .map_err(|e| fs_throw(rt, "open", &path, e))?;
        file.set_len(len)
            .map(|_| Value::Undefined)
            .map_err(|e| fs_throw(rt, "ftruncate", &path, e))
    });

    register_method_on_rooted_host(rt, fs, "chmodSync", |rt, args| {
        let path = required_stat_path(rt, args, "chmodSync")?;
        check_fs(rt, caps::FsOp::Write(path.clone().into()))?;
        let mode = required_fs_mode(rt, args.get(1), "chmodSync")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let permissions = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(&path, permissions)
                .map(|_| Value::Undefined)
                .map_err(|e| fs_throw(rt, "chmod", &path, e))
        }
        #[cfg(windows)]
        {

            let mut perms = std::fs::metadata(&path)
                .map_err(|e| RuntimeError::TypeError(format!("chmodSync: {}", e)))?
                .permissions();
            perms.set_readonly(mode & 0o200 == 0);
            std::fs::set_permissions(&path, perms)
                .map(|_| Value::Undefined)
                .map_err(|e| RuntimeError::TypeError(format!("chmodSync: {}", e)))
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = (path, mode);
            Err(RuntimeError::TypeError(
                "chmodSync: unsupported on this platform".into(),
            ))
        }
    });
    register_method_on_rooted_host(rt, fs, "lchmodSync", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        check_fs(rt, caps::FsOp::Write(path.clone().into()))?;
        let mode = match args.get(1) {
            Some(Value::Number(n)) => *n as mode_t,
            _ => 0o666 as mode_t,
        };
        #[cfg(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd"
        ))]
        {
            let c_path = std::ffi::CString::new(path.as_bytes())
                .map_err(|_| RuntimeError::TypeError("lchmodSync: path contains NUL".into()))?;
            let rc = unsafe { lchmod(c_path.as_ptr(), mode) };
            if rc == 0 {
                Ok(Value::Undefined)
            } else {
                Err(RuntimeError::TypeError(format!(
                    "lchmodSync: {}",
                    std::io::Error::last_os_error()
                )))
            }
        }
        #[cfg(not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd"
        )))]
        {
            let _ = (path, mode);
            Err(RuntimeError::TypeError(
                "lchmodSync: unsupported on this platform".into(),
            ))
        }
    });
    register_method_on_rooted_host(rt, fs, "chownSync", |rt, args| {
        let path = required_chown_path(rt, args, "chownSync")?;
        check_fs(rt, caps::FsOp::Write(path.clone().into()))?;
        if matches!(args.get(1), Some(Value::Number(uid)) if *uid == -1.0)
            && matches!(args.get(2), Some(Value::Number(gid)) if *gid == -1.0)
        {
            return Ok(Value::Undefined);
        }
        let uid = required_chown_id(rt, args.get(1), "uid")?;
        let gid = required_chown_id(rt, args.get(2), "gid")? as gid_t;
        #[cfg(unix)]
        {
            let c_path = std::ffi::CString::new(path.as_bytes())
                .map_err(|_| RuntimeError::TypeError("chownSync: path contains NUL".into()))?;
            let rc = unsafe { libc::chown(c_path.as_ptr(), uid, gid) };
            if rc == 0 {
                Ok(Value::Undefined)
            } else {
                Err(fs_throw(
                    rt,
                    "chown",
                    &path,
                    std::io::Error::last_os_error(),
                ))
            }
        }
        #[cfg(windows)]
        {

            let _ = (path, uid, gid);
            Ok(Value::Undefined)
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = (path, uid, gid);
            Err(RuntimeError::TypeError(
                "chownSync: unsupported on this platform".into(),
            ))
        }
    });
    register_method_on_rooted_host(rt, fs, "lchownSync", |rt, args| {
        let path = required_chown_path(rt, args, "lchownSync")?;
        check_fs(rt, caps::FsOp::Write(path.clone().into()))?;
        if chown_ids_are_no_change(args) {
            return Ok(Value::Undefined);
        }
        let uid = required_chown_id(rt, args.get(1), "uid")?;
        let gid = required_chown_id(rt, args.get(2), "gid")? as gid_t;
        #[cfg(unix)]
        {
            let c_path = std::ffi::CString::new(path.as_bytes())
                .map_err(|_| RuntimeError::TypeError("lchownSync: path contains NUL".into()))?;
            let rc = unsafe { libc::lchown(c_path.as_ptr(), uid, gid) };
            if rc == 0 {
                Ok(Value::Undefined)
            } else {
                Err(fs_throw(
                    rt,
                    "lchown",
                    &path,
                    std::io::Error::last_os_error(),
                ))
            }
        }
        #[cfg(not(unix))]
        {
            let _ = (path, uid, gid);
            Err(RuntimeError::TypeError(
                "lchownSync: unsupported on this platform".into(),
            ))
        }
    });

    register_method_on_rooted_host(rt, fs, "mkdtempSync", |rt, args| {
        let prefix = required_mkdtemp_prefix(rt, args)?;
        let mut attempts = 0u64;
        loop {
            attempts += 1;
            if attempts > 64 {
                return Err(RuntimeError::TypeError(
                    "mkdtempSync: too many collisions".into(),
                ));
            }

            let path = format!("{}{}", prefix, mkdtemp_suffix(attempts));
            match std::fs::create_dir(&path) {
                Ok(()) => {
                    return Ok(Value::String(Rc::new(
                        rusty_js_runtime::value::JsString::from(path),
                    )))
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(fs_throw(rt, "mkdtemp", &path, e)),
            }
        }
    });

    register_method_on_rooted_host(rt, fs, "statfsSync", |rt, args| {
        let path = required_statfs_path(rt, args)?;
        check_fs(rt, caps::FsOp::Stat(path.clone().into()))?;
        let bigint = stat_bigint(rt, args, 1)?;
        let o = new_object(rt);
        let put = |rt: &mut Runtime, k: &str, v: u64| {
            let val = if bigint {
                Value::BigInt(std::rc::Rc::new(
                    rusty_js_runtime::bigint::JsBigInt::from_u64(v),
                ))
            } else {
                Value::Number(v as f64)
            };
            rt.object_set(o, k.into(), val);
        };
        #[cfg(unix)]
        {
            let cpath = std::ffi::CString::new(path.as_bytes()).map_err(|_| {
                fs_io_throw(
                    rt,
                    "statfs",
                    std::io::Error::new(std::io::ErrorKind::InvalidInput, "path contains NUL"),
                )
            })?;
            let mut buf: libc::statfs = unsafe { std::mem::zeroed() };
            if unsafe { libc::statfs(cpath.as_ptr(), &mut buf) } != 0 {
                return Err(fs_throw(
                    rt,
                    "statfs",
                    &path,
                    std::io::Error::last_os_error(),
                ));
            }
            put(rt, "type", buf.f_type as u64);
            put(rt, "bsize", buf.f_bsize as u64);
            #[cfg(any(target_os = "linux", target_os = "android"))]
            let frsize = buf.f_frsize as u64;
            #[cfg(not(any(target_os = "linux", target_os = "android")))]
            let frsize = buf.f_bsize as u64;
            put(rt, "frsize", frsize);
            put(rt, "blocks", buf.f_blocks);
            put(rt, "bfree", buf.f_bfree);
            put(rt, "bavail", buf.f_bavail);
            put(rt, "files", buf.f_files);
            put(rt, "ffree", buf.f_ffree);
        }
        #[cfg(windows)]
        {
            use std::ffi::OsStr;
            use std::os::windows::ffi::OsStrExt;

            extern "system" {
                fn GetVolumePathNameW(
                    lpszFileName: *const u16,
                    lpszVolumePathName: *mut u16,
                    cchBufferLength: u32,
                ) -> i32;
                fn GetDiskFreeSpaceExW(
                    lpDirectoryName: *const u16,
                    lpFreeBytesAvailableToCaller: *mut u64,
                    lpTotalNumberOfBytes: *mut u64,
                    lpTotalNumberOfFreeBytes: *mut u64,
                ) -> i32;
            }

            let wide: Vec<u16> = OsStr::new(&path).encode_wide().chain(Some(0)).collect();
            let mut root = vec![0u16; 32768];
            if unsafe { GetVolumePathNameW(wide.as_ptr(), root.as_mut_ptr(), root.len() as u32) }
                == 0
            {
                return Err(fs_throw(
                    rt,
                    "statfs",
                    &path,
                    std::io::Error::last_os_error(),
                ));
            }
            let mut free_avail = 0u64;
            let mut total = 0u64;
            let mut total_free = 0u64;
            if unsafe {
                GetDiskFreeSpaceExW(root.as_ptr(), &mut free_avail, &mut total, &mut total_free)
            } == 0
            {
                return Err(fs_throw(
                    rt,
                    "statfs",
                    &path,
                    std::io::Error::last_os_error(),
                ));
            }
            let block_size = 4096u64;
            put(rt, "type", 0);
            put(rt, "bsize", block_size);
            put(rt, "frsize", block_size);
            put(rt, "blocks", total / block_size);
            put(rt, "bfree", total_free / block_size);
            put(rt, "bavail", free_avail / block_size);
            put(rt, "files", 0);
            put(rt, "ffree", 0);
        }
        Ok(Value::Object(o))
    });

    trace_startup_snapshot_fs_install_phase("sync_operations", &mut phase_start);

    for (async_name, sync_name) in [
        ("access", "accessSync"),
        ("appendFile", "appendFileSync"),
        ("chmod", "chmodSync"),
        ("chown", "chownSync"),
        ("lchmod", "lchmodSync"),
        ("lchown", "lchownSync"),
        ("copyFile", "copyFileSync"),
        ("cp", "cpSync"),
        ("link", "linkSync"),
        ("readlink", "readlinkSync"),
        ("rename", "renameSync"),
        ("rm", "rmSync"),
        ("rmdir", "rmdirSync"),
        ("symlink", "symlinkSync"),
        ("truncate", "truncateSync"),
        ("mkdtemp", "mkdtempSync"),
        ("statfs", "statfsSync"),
        ("unlink", "unlinkSync"),
        ("mkdir", "mkdirSync"),
        ("utimes", "utimesSync"),
        ("lutimes", "lutimesSync"),
        ("glob", "globSync"),
        ("opendir", "opendirSync"),

        ("open", "openSync"),
        ("close", "closeSync"),
        ("fsync", "fsyncSync"),
        ("fdatasync", "fdatasyncSync"),
        ("fchmod", "fchmodSync"),
        ("fchown", "fchownSync"),
        ("fstat", "fstatSync"),
        ("ftruncate", "ftruncateSync"),
        ("futimes", "futimesSync"),
        ("write", "writeSync"),
        ("read", "readSync"),
        ("readv", "readvSync"),
        ("writev", "writevSync"),
    ] {
        let key = sync_name.to_string();
        let takes_fd = matches!(
            async_name,
            "appendFile"
                | "close"
                | "fdatasync"
                | "fchmod"
                | "fchown"
                | "fsync"
                | "fstat"
                | "ftruncate"
                | "futimes"
                | "read"
                | "readv"
                | "write"
                | "writev"
        );
        register_method_on_rooted_host(rt, fs, async_name, move |rt, args| {
            let fs_global = match rt.global_get("fs") {
                Value::Object(id) => id,
                _ => return Ok(Value::Object(new_promise(rt))),
            };
            let sync_fn = rt.object_get(fs_global, &key);

            let called_as_promises = matches!(
                (rt.current_this(), rt.object_get(fs_global, "promises")),
                (Value::Object(this), Value::Object(promises)) if this == promises
            );

            let callback = (!called_as_promises)
                .then(|| trailing_callback(rt, args))
                .flatten();
            if async_name == "close" && args.len() > 1 && callback.is_none() {
                return Err(RuntimeError::Thrown(fs_error_object_full(
                    rt,
                    "ERR_INVALID_ARG_TYPE",
                    "The \"cb\" argument must be of type function",
                    None,
                    None,
                )));
            }
            let mut argv: Vec<Value> = args.to_vec();
            if callback.is_some() && argv.last().map(|v| rt.is_callable(v)).unwrap_or(false) {
                argv.pop();
            }
            if !called_as_promises && callback.is_none() {
                let argument = if async_name == "opendir" {
                    "callback"
                } else {
                    "cb"
                };
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!("The \"{argument}\" argument must be of type function"),
                ));
            }

            if async_name == "read" && !called_as_promises {
                let needs_default_buffer = matches!(argv.get(1), None | Some(Value::Null));
                let options_only = match argv.get(1) {
                    Some(Value::Object(id)) if rt.typed_array_view_bytes(*id).is_none() => {
                        matches!(read_stream_option(rt, *id, "buffer")?, Value::Undefined)
                    }
                    _ => false,
                };
                if needs_default_buffer || options_only {
                    let buffer = crate::node_stubs::intrinsic_buffer_from_bytes(rt, &[0; 16_384]);
                    if options_only {
                        argv.insert(1, buffer);
                    } else if argv.len() == 1 {
                        argv.push(buffer);
                    } else {
                        argv[1] = buffer;
                    }
                }
            }

            if async_name == "appendFile" && !called_as_promises {
                let encoding = arg_encoding(rt, &argv, 2);
                let _ = required_fs_write_data_bytes(
                    rt,
                    argv.get(1),
                    encoding.as_deref(),
                    "data",
                    "appendFile",
                )?;
            }
            if async_name == "readFile" && !called_as_promises {
                require_file_url_scheme(rt, &argv, 0)?;
            }
            if async_name == "readlink" {
                let _ = required_stat_path(rt, &argv, "readlink")?;
            }
            if async_name == "link" && !called_as_promises {
                let _ = required_link_path(rt, &argv, 0, "existingPath")?;
                let _ = required_link_path(rt, &argv, 1, "newPath")?;
            }
            if async_name == "rename" && !called_as_promises {
                let _ = required_link_path(rt, &argv, 0, "oldPath")?;
                let _ = required_link_path(rt, &argv, 1, "newPath")?;
            }
            if async_name == "rmdir" && !called_as_promises {
                let _ = required_stat_path(rt, &argv, "rmdir")?;
                let recursive = match argv.get(1) {
                    Some(Value::Object(id)) => {
                        matches!(
                            read_stream_option(rt, *id, "recursive")?,
                            Value::Boolean(true)
                        )
                    }
                    _ => false,
                };
                if recursive {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_VALUE",
                        "The property 'options.recursive' is no longer supported. Received true",
                    ));
                }
            }
            if async_name == "symlink" && !called_as_promises {
                let _ = required_symlink_args(rt, &argv)?;
            }
            if async_name == "copyFile" && !called_as_promises {
                let _ = required_copy_file_args(rt, &argv)?;
            }

            if async_name == "cp" {
                let _ = required_cp_options(rt, &argv)?;
            }
            if async_name == "mkdir" && !called_as_promises {
                let _ = required_stat_path(rt, &argv, "mkdir")?;
                let _ = required_mkdir_recursive(rt, &argv)?;
            }
            if async_name == "mkdtemp" && !called_as_promises {
                let _ = required_mkdtemp_prefix(rt, &argv)?;
            }
            if async_name == "access" && !called_as_promises && callback.is_none() {
                let message = "The \"cb\" argument must be of type function";
                let error =
                    rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", message)
                        .map(|id| {
                            rt.object_set(
                                id,
                                "code".into(),
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    "ERR_INVALID_ARG_TYPE",
                                ))),
                            );
                            Value::Object(id)
                        })
                        .unwrap_or_else(|| {
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message)))
                        });
                return Err(RuntimeError::Thrown(error));
            }
            if matches!(async_name, "chown" | "lchown") && !called_as_promises && callback.is_none()
            {
                let message = "The \"cb\" argument must be of type function";
                let error =
                    rusty_js_runtime::intrinsics::make_error_instance(rt, "TypeError", message)
                        .map(|id| {
                            rt.object_set(
                                id,
                                "code".into(),
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    "ERR_INVALID_ARG_TYPE",
                                ))),
                            );
                            Value::Object(id)
                        })
                        .unwrap_or_else(|| {
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(message)))
                        });
                return Err(RuntimeError::Thrown(error));
            }

            if async_name == "access" && callback.is_some() {
                required_stat_path(rt, &argv, "access")?;
                required_access_mode(rt, &argv)?;
            }

            if matches!(async_name, "utimes" | "lutimes") && callback.is_some() {
                required_stat_path(rt, &argv, async_name)?;
            }
            if async_name == "statfs" && !called_as_promises {
                let _ = required_statfs_path(rt, &argv)?;
            }
            if async_name == "unlink" && !called_as_promises {
                let _ = required_stat_path(rt, &argv, "unlink")?;
            }
            if async_name == "truncate" && !called_as_promises {
                let _ = required_truncate_len(rt, argv.get(1))?;
            }
            if async_name == "chmod" && !called_as_promises {
                required_stat_path(rt, &argv, "chmod")?;
                let _ = required_fs_mode(rt, argv.get(1), "chmod")?;
            }
            if matches!(async_name, "chown" | "lchown") && callback.is_some() {
                required_chown_path(rt, &argv, async_name)?;
                let _ = required_chown_id(rt, argv.get(1), "uid")?;
                let _ = required_chown_id(rt, argv.get(2), "gid")?;
            }
            if async_name == "fchmod" && !called_as_promises {
                let _ = required_fs_mode(rt, argv.get(1), "fchmod")?;
            }
            if async_name == "open" {
                let _ = required_stat_path(rt, &argv, "open")?;
                let _ = required_open_flags(rt, argv.get(1))?;
                let _ = required_open_mode(rt, argv.get(2))?;
            }
            if async_name == "opendir" && !called_as_promises {
                let _ = required_stat_path(rt, &argv, "opendir")?;
                required_opendir_buffer_size(rt, &argv)?;
            }
            if takes_fd {
                normalize_filehandle_fd_arg(rt, &mut argv);

                if async_name != "appendFile" || matches!(argv.first(), Some(Value::Number(_))) {
                    required_numeric_fd(rt, &argv, async_name)?;
                }
            }
            let stat_signal = if async_name == "fstat" {
                fs_option_abort_signal(rt, &argv, 1)?
            } else {
                None
            };

            let append_signal = if async_name == "appendFile" {
                match fs_option_abort_signal(rt, &argv, 2) {
                    Ok(signal) => signal,
                    Err(error) if called_as_promises => {
                        let promise = new_promise(rt);
                        let error = fs_error_from_runtime(rt, error);
                        reject_promise(rt, promise, error);
                        return Ok(Value::Object(promise));
                    }
                    Err(error) => return Err(error),
                }
            } else {
                None
            };

            if async_name == "fchown" && !called_as_promises {
                let _ = required_chown_id(rt, argv.get(1), "uid")?;
                let _ = required_chown_id(rt, argv.get(2), "gid")?;
            }

            if async_name == "read" {
                let _ = required_read_call(rt, &argv, "read")?;
            }
            if async_name == "write" {
                let _ = required_write_call(rt, &argv, "write")?;
            }
            if async_name == "readv" {
                let _ = required_readv_call(rt, &argv, "readv")?;
            }
            if async_name == "writev" {
                let _ = required_readv_call(rt, &argv, "writev")?;
            }
            let read_callback_buffer =
                if matches!(async_name, "read" | "readv" | "write" | "writev") {
                    argv.get(1).cloned().unwrap_or(Value::Undefined)
                } else {
                    Value::Undefined
                };
            let result = rt.call_function(sync_fn, Value::Object(fs_global), argv);

            if !called_as_promises
                && matches!(
                    async_name,
                    "chmod" | "mkdir" | "rmdir" | "utimes" | "lutimes"
                )
            {
                if let Err(error) = &result {
                    if is_access_denied(rt, error).is_some() {
                        return result;
                    }
                }
            }
            if async_name == "fstat" {
                let result = result.map_err(|error| fs_error_from_runtime(rt, error));
                return Ok(dispatch_abortable_stat_result(
                    rt,
                    args,
                    result,
                    stat_signal,
                ));
            }
            if async_name == "appendFile" && called_as_promises {
                let result = result.map_err(|error| fs_error_from_runtime(rt, error));
                let promise = new_promise(rt);
                let mut roots = vec![promise];
                if let Some(signal) = append_signal {
                    roots.push(signal);
                }
                if let Err(Value::Object(error)) = &result {
                    roots.push(*error);
                }
                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "fs.promises.appendFile completion",
                    roots,
                    move |rt| {
                        let aborted = append_signal.and_then(|signal| {
                            matches!(rt.object_get(signal, "aborted"), Value::Boolean(true))
                                .then(|| fs_abort_error(rt, rt.object_get(signal, "reason")))
                        });
                        match aborted {
                            Some(error) => reject_promise(rt, promise, error),
                            None => match result {
                                Ok(value) => resolve_promise(rt, promise, value),
                                Err(error) => reject_promise(rt, promise, error),
                            },
                        }
                        Ok(())
                    },
                );
                return Ok(Value::Object(promise));
            }
            if let Some(cb) = callback {

                let cb_args = match result {
                    Ok(v) if matches!(async_name, "read" | "readv" | "write" | "writev") => {
                        vec![Value::Null, v, read_callback_buffer]
                    }
                    Ok(v) => vec![Value::Null, v],
                    Err(e) => vec![fs_error_from_runtime(rt, e)],
                };
                let async_resource = new_object(rt);
                let _ = crate::node_stubs::async_hooks_emit_init_for_global(
                    rt,
                    "FSREQCALLBACK",
                    Value::Object(async_resource),
                )?;
                let roots = crate::timer::roots_for_callback_with_resource(
                    &cb,
                    &cb_args,
                    Some(async_resource),
                );
                let agent_id = rt.agent_id();
                ACTIVE_CALLBACK_REQUESTS.with(|requests| {
                    requests.borrow_mut().push((agent_id, async_resource));
                });
                rt.enqueue_host_phase_rooted(
                    HostEnqueuePhase::HostCompletionMacrotask,
                    "fs async callback",
                    roots,
                    move |rt| {
                        ACTIVE_CALLBACK_REQUESTS.with(|requests| {
                            let mut requests = requests.borrow_mut();
                            if let Some(index) = requests.iter().position(|(owner, request)| {
                                *owner == agent_id && *request == async_resource
                            }) {
                                requests.remove(index);
                            }
                        });

                        crate::node_stubs::async_hooks_call_with_global_resource(
                            rt,
                            async_resource,
                            cb,
                            Value::Undefined,
                            cb_args,
                        )?;
                        Ok(())
                    },
                );
                return Ok(Value::Undefined);
            }
            let p = new_promise(rt);
            match result {
                Ok(v) => resolve_promise(rt, p, v),
                Err(e) => {
                    let err = fs_error_from_runtime(rt, e);
                    let err = fs_annotate_async_rejection_stack(rt, err, async_name);
                    reject_promise(rt, p, err);
                }
            }
            Ok(Value::Object(p))
        });
    }

    attach_scalar_io_promisify(rt, fs, "read", "bytesRead");
    attach_scalar_io_promisify(rt, fs, "write", "bytesWritten");
    attach_exists_promisify(rt, fs);
    attach_vector_io_promisify(rt, fs, "readv", "bytesRead");
    attach_vector_io_promisify(rt, fs, "writev", "bytesWritten");

    #[cfg(not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd"
    )))]
    {
        rt.object_set(fs, "lchmod".into(), Value::Undefined);
        rt.object_set(fs, "lchmodSync".into(), Value::Undefined);
    }

    trace_startup_snapshot_fs_install_phase("async_adapters", &mut phase_start);

    register_method_on_rooted_host(rt, fs, "openSync", |rt, args| {
        let path = required_stat_path(rt, args, "openSync")?;
        required_open_flags(rt, args.get(1))?;
        let numeric_flags = match args.get(1) {
            Some(Value::Number(n)) if n.is_finite() && n.fract() == 0.0 => Some(*n as i32),
            _ => None,
        };
        let flags = match args.get(1) {
            Some(Value::String(s)) => s.as_str().to_string(),
            _ => "r".into(),
        };
        let mut opts = std::fs::OpenOptions::new();
        if let Some(raw) = numeric_flags {
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                let access = raw & libc::O_ACCMODE;
                opts.read(access != libc::O_WRONLY);
                opts.write(access != libc::O_RDONLY);
                let create = raw & libc::O_CREAT != 0;
                let exclusive = raw & libc::O_EXCL != 0;
                opts.create(create && !exclusive);
                opts.create_new(create && exclusive);
                opts.truncate(raw & libc::O_TRUNC != 0);
                opts.append(raw & libc::O_APPEND != 0);
                let handled =
                    libc::O_ACCMODE | libc::O_CREAT | libc::O_EXCL | libc::O_TRUNC | libc::O_APPEND;
                opts.custom_flags(raw & !handled);
            }
            #[cfg(not(unix))]
            {
                opts.read(raw & 0x3 != 1).write(raw & 0x3 != 0);
            }
        } else {

            match flags.as_str() {
                "r" => {
                    opts.read(true);
                }
                "r+" => {
                    opts.read(true).write(true);
                }
                "w" => {
                    opts.write(true).create(true).truncate(true);
                }
                "w+" => {
                    opts.read(true).write(true).create(true).truncate(true);
                }
                "a" => {
                    opts.append(true).create(true);
                }
                "a+" => {
                    opts.read(true).append(true).create(true);
                }
                "wx" => {
                    opts.write(true).create_new(true);
                }
                "wx+" => {
                    opts.read(true).write(true).create_new(true);
                }
                "ax" => {
                    opts.append(true).create_new(true);
                }
                "ax+" => {
                    opts.read(true).append(true).create_new(true);
                }
                _ => {
                    opts.read(true);
                }
            }
        }

        let mode = required_open_mode(rt, args.get(2))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(mode);
        }
        let file = opts
            .open(&path)
            .map_err(|e| fs_throw(rt, "open", &path, e))?;
        let (fd, duplicate_unmanaged) = rt.node_fs_fd_insert(file);
        if duplicate_unmanaged {
            emit_unmanaged_fd_warning(
                rt,
                format!("File descriptor {fd} opened in unmanaged mode twice"),
            );
        }
        Ok(Value::Number(fd as f64))
    });
    register_method_on_rooted_host(rt, fs, "closeSync", |rt, args| {
        let fd = required_numeric_fd(rt, args, "closeSync")?;

        if (0..=2).contains(&fd) {
            #[cfg(unix)]
            unsafe {
                libc::close(fd);
            }
            crate::process::replace_closed_stdio_stream(rt, fd);
            return Ok(Value::Undefined);
        }
        let foreign_close = rt.node_fs_fd_close_warns(fd);
        match rt.node_fs_fd_remove(fd) {
            Some(_) if foreign_close => {
                emit_unmanaged_fd_warning(
                    rt,
                    format!("File descriptor {fd} closed but not opened in unmanaged mode"),
                );
                Ok(Value::Undefined)
            }
            Some(_) => Ok(Value::Undefined),
            None => Err(RuntimeError::Thrown(fs_error_object_full(
                rt,
                "EBADF",
                "EBADF: bad file descriptor, close",
                Some("close"),
                None,
            ))),
        }
    });
    register_method_on_rooted_host(rt, fs, "fsyncSync", |rt, args| {
        let fd = match args.first() {
            Some(Value::Number(n)) => *n as i32,
            _ => -1,
        };
        let file = rt.node_fs_fd_get(fd).ok_or_else(|| {
            RuntimeError::Thrown(fs_error_object_full(
                rt,
                "EBADF",
                "EBADF: bad file descriptor, fsync",
                Some("fsync"),
                None,
            ))
        })?;
        let result = file
            .lock()
            .unwrap()
            .sync_all()
            .map(|_| Value::Undefined)
            .map_err(|e| RuntimeError::TypeError(format!("fsyncSync: {}", e)));
        result
    });
    register_method_on_rooted_host(rt, fs, "fdatasyncSync", |rt, args| {
        let fd = match args.first() {
            Some(Value::Number(n)) => *n as i32,
            _ => -1,
        };
        let file = rt.node_fs_fd_get(fd).ok_or_else(|| {
            RuntimeError::Thrown(fs_error_object_full(
                rt,
                "EBADF",
                "EBADF: bad file descriptor, fdatasync",
                Some("fdatasync"),
                None,
            ))
        })?;
        let result = file
            .lock()
            .unwrap()
            .sync_data()
            .map(|_| Value::Undefined)
            .map_err(|e| RuntimeError::TypeError(format!("fdatasyncSync: {}", e)));
        result
    });
    register_method_on_rooted_host(rt, fs, "ftruncateSync", |rt, args| {
        let fd = match args.first() {
            Some(Value::Number(n)) => *n as i32,
            _ => -1,
        };
        let len = required_truncate_len(rt, args.get(1))?;
        let file = rt.node_fs_fd_get(fd).ok_or_else(|| {
            RuntimeError::Thrown(fs_error_object_full(
                rt,
                "EBADF",
                "EBADF: bad file descriptor, ftruncate",
                Some("ftruncate"),
                None,
            ))
        })?;
        let result = file
            .lock()
            .unwrap()
            .set_len(len)
            .map(|_| Value::Undefined)
            .map_err(|e| RuntimeError::TypeError(format!("ftruncateSync: {}", e)));
        result
    });
    register_method_on_rooted_host(rt, fs, "futimesSync", |rt, args| {
        let fd = match args.first() {
            Some(Value::Number(n)) => *n as i32,
            _ => -1,
        };
        let atime_s = utimes_arg_secs(rt, args.get(1));
        let mtime_s = utimes_arg_secs(rt, args.get(2));
        let file = rt.node_fs_fd_get(fd).ok_or_else(|| {
            RuntimeError::Thrown(fs_error_object_full(
                rt,
                "EBADF",
                "EBADF: bad file descriptor, futime",
                Some("futime"),
                None,
            ))
        })?;
        let to_st = |s: f64| -> std::time::SystemTime {
            let dur = std::time::Duration::from_secs_f64(s.max(0.0));
            std::time::UNIX_EPOCH + dur
        };
        let times = std::fs::FileTimes::new()
            .set_accessed(to_st(atime_s))
            .set_modified(to_st(mtime_s));
        let result = file
            .lock()
            .unwrap()
            .set_times(times)
            .map(|_| Value::Undefined)
            .map_err(|e| RuntimeError::TypeError(format!("futimesSync: {}", e)));
        result
    });
    register_method_on_rooted_host(rt, fs, "writeSync", |rt, args| {
        use std::io::Write;
        let (fd, data, position) = required_write_call(rt, args, "writeSync")?;

        if fd == 1 || fd == 2 {
            let n = data.len();
            if fd == 1 {
                let mut out = std::io::stdout();
                let _ = out.write_all(&data);
                let _ = out.flush();
            } else {
                let mut err = std::io::stderr();
                let _ = err.write_all(&data);
                let _ = err.flush();
            }
            return Ok(Value::Number(n as f64));
        }

        let file = rt.node_fs_fd_get_mut(fd).ok_or_else(|| {
            RuntimeError::Thrown(fs_error_object_full(
                rt,
                "EBADF",
                "EBADF: bad file descriptor, write",
                Some("write"),
                None,
            ))
        })?;
        let mut file = file.lock().unwrap();
        use std::io::{Seek, SeekFrom};
        let saved = match position {
            Some(pos) => {
                let cur = file.stream_position().ok();
                file.seek(SeekFrom::Start(pos))
                    .map_err(|e| RuntimeError::TypeError(format!("writeSync: {}", e)))?;
                cur
            }
            None => None,
        };
        let n = match file.write(&data) {
            Ok(n) => n,
            Err(error) => return Err(fs_fd_operation_error(rt, "write", error)?),
        };
        if let Some(cur) = saved {
            let _ = file.seek(SeekFrom::Start(cur));
        }
        Ok(Value::Number(n as f64))
    });
    register_method_on_rooted_host(rt, fs, "readSync", |rt, args| {
        use std::io::Read;

        let (fd, buffer, offset, length, position) = required_read_call(rt, args, "readSync")?;
        let mut buf = vec![0u8; length];

        let file = rt.node_fs_fd_get_mut(fd).ok_or_else(|| {
            RuntimeError::Thrown(fs_error_object_full(
                rt,
                "EBADF",
                "EBADF: bad file descriptor, read",
                Some("read"),
                None,
            ))
        })?;
        let mut file = file.lock().unwrap();
        use std::io::{Seek, SeekFrom};
        let saved = match position {
            Some(pos) => {
                let cur = file.stream_position().ok();
                file.seek(SeekFrom::Start(pos))
                    .map_err(|e| fs_io_throw(rt, "read", e))?;
                cur
            }
            None => None,
        };
        let n = file
            .read(&mut buf)
            .map_err(|e| fs_io_throw(rt, "read", e))?;
        if let Some(cur) = saved {
            let _ = file.seek(SeekFrom::Start(cur));
        }

        let source = crate::node_stubs::intrinsic_buffer_from_bytes(rt, &buf[..n]);
        let set = rt.object_get(buffer, "set");
        rt.call_function(
            set,
            Value::Object(buffer),
            vec![source, Value::Number(offset as f64)],
        )?;
        Ok(Value::Number(n as f64))
    });
    register_method_on_rooted_host(rt, fs, "fstatSync", |rt, args| {
        let fd = required_numeric_fd(rt, args, "fstatSync")?;
        let bigint = stat_bigint(rt, args, 1)?;
        let md = {
            if let Some(file) = rt.node_fs_fd_get(fd) {
                file.lock()
                    .unwrap()
                    .metadata()
                    .map_err(|e| RuntimeError::TypeError(format!("fstatSync: {}", e)))?
            } else {

                #[cfg(target_os = "linux")]
                {
                    std::fs::metadata(format!("/proc/self/fd/{fd}")).map_err(|_| {
                        RuntimeError::Thrown(fs_error_object_full(
                            rt,
                            "EBADF",
                            "EBADF: bad file descriptor, fstat",
                            Some("fstat"),
                            None,
                        ))
                    })?
                }
                #[cfg(not(target_os = "linux"))]
                {
                    return Err(RuntimeError::Thrown(fs_error_object_full(
                        rt,
                        "EBADF",
                        "EBADF: bad file descriptor, fstat",
                        Some("fstat"),
                        None,
                    )));
                }
            }
        };
        Ok(Value::Object(stat_object_opt(rt, &md, bigint)))
    });
    register_method_on_rooted_host(rt, fs, "fchmodSync", |rt, args| {
        let fd = required_numeric_fd(rt, args, "fchmodSync")?;
        let mode = required_fs_mode(rt, args.get(1), "fchmodSync")?;
        let file = rt.node_fs_fd_get(fd).ok_or_else(|| {
            RuntimeError::Thrown(fs_error_object_full(
                rt,
                "EBADF",
                "EBADF: bad file descriptor, fchmod",
                Some("fchmod"),
                None,
            ))
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let permissions = std::fs::Permissions::from_mode(mode);
            let result = file
                .lock()
                .unwrap()
                .set_permissions(permissions)
                .map(|_| Value::Undefined)
                .map_err(|e| RuntimeError::TypeError(format!("fchmodSync: {}", e)));
            result
        }
        #[cfg(not(unix))]
        {
            let _ = (file, mode);
            Err(RuntimeError::TypeError(
                "fchmodSync: unsupported on this platform".into(),
            ))
        }
    });
    register_method_on_rooted_host(rt, fs, "fchownSync", |rt, args| {
        let fd = required_numeric_fd(rt, args, "fchownSync")?;
        let uid = required_chown_id(rt, args.get(1), "uid")?;
        let gid = required_chown_id(rt, args.get(2), "gid")? as gid_t;
        let _file = rt.node_fs_fd_get(fd).ok_or_else(|| {
            RuntimeError::Thrown(fs_error_object_full(
                rt,
                "EBADF",
                "EBADF: bad file descriptor, fchown",
                Some("fchown"),
                None,
            ))
        })?;
        if chown_ids_are_no_change(args) {
            return Ok(Value::Undefined);
        }
        #[cfg(unix)]
        {
            let rc = unsafe { libc::fchown(fd, uid, gid) };
            if rc == 0 {
                Ok(Value::Undefined)
            } else {
                Err(RuntimeError::TypeError(format!(
                    "fchownSync: {}",
                    std::io::Error::last_os_error()
                )))
            }
        }
        #[cfg(not(unix))]
        {
            let _ = (fd, uid, gid);
            Err(RuntimeError::TypeError(
                "fchownSync: unsupported on this platform".into(),
            ))
        }
    });

    register_method_on_rooted_host(rt, fs, "utimesSync", |rt, args| {
        let path = required_stat_path(rt, args, "utimesSync")?;
        check_fs(rt, caps::FsOp::Write(path.clone().into()))?;
        let atime_s = utimes_arg_secs(rt, args.get(1));
        let mtime_s = utimes_arg_secs(rt, args.get(2));
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .or_else(|_| std::fs::OpenOptions::new().read(true).open(&path))
            .map_err(|e| fs_throw(rt, "utime", &path, e))?;
        let to_st = |s: f64| -> std::time::SystemTime {
            let dur = std::time::Duration::from_secs_f64(s.max(0.0));
            std::time::UNIX_EPOCH + dur
        };
        let times = std::fs::FileTimes::new()
            .set_accessed(to_st(atime_s))
            .set_modified(to_st(mtime_s));
        file.set_times(times)
            .map(|_| Value::Undefined)
            .map_err(|e| fs_throw(rt, "utime", &path, e))
    });

    register_method_on_rooted_host(rt, fs, "lutimesSync", |rt, args| {
        let path = required_stat_path(rt, args, "lutimesSync")?;
        check_fs(rt, caps::FsOp::Write(path.clone().into()))?;
        let atime_s = utimes_arg_secs(rt, args.get(1));
        let mtime_s = utimes_arg_secs(rt, args.get(2));
        #[cfg(unix)]
        {
            let c_path = CString::new(path.as_str())
                .map_err(|_| RuntimeError::TypeError("lutimesSync: path contains NUL".into()))?;
            let times = [seconds_to_timespec(atime_s), seconds_to_timespec(mtime_s)];
            let rc = unsafe {
                libc::utimensat(
                    libc::AT_FDCWD,
                    c_path.as_ptr(),
                    times.as_ptr(),
                    libc::AT_SYMLINK_NOFOLLOW,
                )
            };
            if rc == 0 {
                Ok(Value::Undefined)
            } else {
                Err(RuntimeError::TypeError(format!(
                    "lutimesSync: {}",
                    std::io::Error::last_os_error()
                )))
            }
        }
        #[cfg(not(unix))]
        {
            let _ = (path, atime_s, mtime_s);
            Err(RuntimeError::TypeError(
                "lutimesSync: unsupported on this platform".into(),
            ))
        }
    });

    register_method_on_rooted_host(rt, fs, "globSync", |rt, args| {

        let patterns: Vec<String> = match args.first() {
            Some(Value::Object(id))
                if matches!(
                    rt.obj(*id).internal_kind,
                    rusty_js_runtime::value::InternalKind::Array
                ) =>
            {
                let len = rt.array_length(*id);
                (0..len)
                    .filter_map(|i| match rt.object_get(*id, &i.to_string()) {
                        Value::String(s) => Some(s.as_str().to_string()),
                        _ => None,
                    })
                    .collect()
            }
            _ => vec![arg_string(args, 0)],
        };

        let (cwd, exclude) = match args.get(1) {
            Some(Value::Object(id)) => {
                let cwd = match rt.object_get(*id, "cwd") {
                    Value::String(s) => s.as_str().to_string(),
                    _ => ".".to_string(),
                };
                let exclude = match rt.object_get(*id, "exclude") {
                    Value::Object(f) if rt.is_callable(&Value::Object(f)) => Some(f),
                    _ => None,
                };
                (cwd, exclude)
            }
            _ => (".".to_string(), None),
        };
        check_fs(rt, caps::FsOp::List(cwd.clone().into()))?;
        let mut results: Vec<String> = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        for pattern in &patterns {
            let is_abs = pattern.starts_with('/');
            let (walk_start, walk_pat) = if is_abs {
                ("/".to_string(), pattern.trim_start_matches('/').to_string())
            } else {
                (cwd.clone(), pattern.clone())
            };
            let mut r: Vec<String> = Vec::new();
            glob_walk(rt, &walk_start, &walk_pat, exclude, &mut r)?;
            for mut p in r {
                if is_abs {
                    p = format!("/{p}");
                }
                if seen.insert(p.clone()) {
                    results.push(p);
                }
            }
        }
        let arr = rt.alloc_object(Object::new_array());
        for (i, p) in results.iter().enumerate() {
            rt.object_set(
                arr,
                i.to_string(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(p.clone()))),
            );
        }
        rt.object_set(arr, "length".into(), Value::Number(results.len() as f64));
        Ok(Value::Object(arr))
    });

    register_method_on_rooted_host(rt, fs, "opendirSync", |rt, args| {
        let path = required_stat_path(rt, args, "opendirSync")?;
        validate_opendir_encoding(rt, args)?;
        required_opendir_buffer_size(rt, args)?;
        let recursive = opendir_recursive_option(rt, args)?;
        check_fs(rt, caps::FsOp::List(path.clone().into()))?;
        let dir = dir_object(rt, path, recursive)?;
        Ok(Value::Object(dir))
    });

    register_method_on_rooted_host(rt, fs, "readvSync", |rt, args| {
        use std::io::Read;
        let (fd, targets, position) = required_readv_call(rt, args, "readvSync")?;

        let mut chunks: Vec<(ObjectRef, Vec<u8>)> = Vec::with_capacity(targets.len());
        let mut total = 0usize;
        {
            let file = rt.node_fs_fd_get_mut(fd).ok_or_else(|| {
                RuntimeError::Thrown(fs_error_object_full(
                    rt,
                    "EBADF",
                    "EBADF: bad file descriptor, read",
                    Some("read"),
                    None,
                ))
            })?;
            let mut file = file.lock().unwrap();
            use std::io::{Seek, SeekFrom};
            let saved = match position {
                Some(position) => {
                    let current = file.stream_position().ok();
                    file.seek(SeekFrom::Start(position))
                        .map_err(|e| fs_io_throw(rt, "read", e))?;
                    current
                }
                None => None,
            };
            for (id, blen) in &targets {
                let mut b = vec![0u8; *blen];
                let n = file.read(&mut b).map_err(|e| fs_io_throw(rt, "read", e))?;
                total += n;
                b.truncate(n);
                let short = n < *blen;
                chunks.push((*id, b));
                if short {
                    break;
                }
            }
            if let Some(current) = saved {
                let _ = file.seek(SeekFrom::Start(current));
            }
        }
        for (id, bytes) in chunks {
            for (i, byte) in bytes.iter().enumerate() {
                rt.object_set(id, i.to_string(), Value::Number(*byte as f64));
            }
        }
        Ok(Value::Number(total as f64))
    });

    register_method_on_rooted_host(rt, fs, "writevSync", |rt, args| {
        use std::io::Write;
        let (fd, targets, position) = required_readv_call(rt, args, "writevSync")?;

        let mut all_bytes: Vec<Vec<u8>> = Vec::with_capacity(targets.len());
        for (buffer, _) in targets {
            all_bytes.push(rt.typed_array_view_bytes(buffer).unwrap_or_default());
        }
        let file = rt.node_fs_fd_get_mut(fd).ok_or_else(|| {
            RuntimeError::Thrown(fs_error_object_full(
                rt,
                "EBADF",
                "EBADF: bad file descriptor, write",
                Some("write"),
                None,
            ))
        })?;
        let mut file = file.lock().unwrap();
        use std::io::{Seek, SeekFrom};
        let saved = match position {
            Some(position) => {
                let current = file.stream_position().ok();
                file.seek(SeekFrom::Start(position))
                    .map_err(|e| fs_io_throw(rt, "write", e))?;
                current
            }
            None => None,
        };
        let mut total = 0usize;
        for chunk in all_bytes {
            let n = file
                .write(&chunk)
                .map_err(|e| fs_io_throw(rt, "write", e))?;
            total += n;
        }
        if let Some(current) = saved {
            let _ = file.seek(SeekFrom::Start(current));
        }
        Ok(Value::Number(total as f64))
    });

    register_method_on_rooted_host(rt, fs, "openAsBlob", |rt, args| {

        rt.materialize_lazy_global("ReadableStream");
        let path = required_stat_path(rt, args, "openAsBlob")?;
        let mime = match args.get(1) {
            Some(Value::Object(id)) => match rt.object_get(*id, "type") {
                Value::String(s) => s.as_str().to_string(),
                Value::Undefined => "".into(),
                _ => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"options.type\" property must be of type string",
                    ))
                }
            },
            None | Some(Value::Undefined) => "".into(),
            _ => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"options\" argument must be of type object",
                ))
            }
        };
        let p = new_promise(rt);
        match std::fs::metadata(&path) {
            Ok(meta) if meta.is_file() => {
                let blob = build_file_backed_blob(rt, path, &meta, mime);
                resolve_promise(rt, p, Value::Object(blob));
            }
            Ok(_) => reject_promise(
                rt,
                p,
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    "openAsBlob: path is not a file",
                ))),
            ),
            Err(e) => {
                let reason = match fs_throw(rt, "stat", &path, e) {
                    RuntimeError::Thrown(value) => value,
                    other => Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                        format!("{other:?}"),
                    ))),
                };
                reject_promise(rt, p, reason);
            }
        }
        Ok(Value::Object(p))
    });

    register_method_on_rooted_host(rt, fs, "openAsBlobSync", |rt, args| {
        rt.materialize_lazy_global("ReadableStream");
        let path = required_stat_path(rt, args, "openAsBlobSync")?;
        let mime = match args.get(1) {
            Some(Value::Object(id)) => match rt.object_get(*id, "type") {
                Value::String(s) => s.as_str().to_string(),
                Value::Undefined => "".into(),
                _ => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"options.type\" property must be of type string",
                    ))
                }
            },
            None | Some(Value::Undefined) => "".into(),
            _ => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"options\" argument must be of type object",
                ))
            }
        };
        match std::fs::metadata(&path) {
            Ok(meta) if meta.is_file() => {
                Ok(Value::Object(build_file_backed_blob(rt, path, &meta, mime)))
            }
            Ok(_) => Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_ARG_TYPE",
                "The \"path\" argument must be a file",
            )),
            Err(e) => Err(fs_throw(rt, "stat", &path, e)),
        }
    });

    register_method_on_rooted_host(rt, fs, "watch", |rt, args| {
        require_watch_path(rt, args)?;
        let path = arg_path_or_url(rt, args, 0);
        if std::fs::metadata(&path).is_err() && stat_throw_if_no_entry(rt, args, 1)? {
            return Err(fs_watch_entry_error(rt, &path));
        }
        let mut recursive = false;
        let mut filename_encoding = None;
        let mut ignore = None;
        let mut persistent = true;
        let mut signal = None;
        if let Some(Value::Object(options)) = args.get(1) {
            let recursive_option = read_stream_option(rt, *options, "recursive")?;
            if !matches!(recursive_option, Value::Undefined | Value::Boolean(_)) {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    &format!(
                        "The \"options.recursive\" property must be of type boolean. Received {}",
                        rusty_js_runtime::abstract_ops::to_string(&recursive_option).as_str()
                    ),
                ));
            }
            recursive = matches!(recursive_option, Value::Boolean(true));
            if let Value::String(value) = read_stream_option(rt, *options, "encoding")? {
                filename_encoding = Some(value.as_str().to_string());
            }
            persistent = !matches!(
                read_stream_option(rt, *options, "persistent")?,
                Value::Boolean(false)
            );
            let signal_option = read_stream_option(rt, *options, "signal")?;
            if !matches!(signal_option, Value::Undefined) {
                signal = Some(signal_option);
            }
            let ignore_option = read_stream_option(rt, *options, "ignore")?;
            if !matches!(ignore_option, Value::Undefined) {
                validate_watch_ignore(rt, &ignore_option)?;
                ignore = Some(ignore_option);
            }
        }
        let watcher = rt.alloc_object(rusty_js_runtime::value::Object::new_ordinary());
        install_fs_emitter(rt, watcher);
        let id = register_watcher(
            rt,
            path,
            Vec::new(),
            ignore,
            filename_encoding,
            recursive,
            watcher,
              200,
            false,
            false,
        );
        rt.object_set(watcher, "__watch_id".into(), Value::Number(id as f64));
        set_watcher_ref(rt, id, persistent);
        let listeners: Vec<Value> = args
            .iter()
            .filter(|value| rt.is_callable(value))
            .cloned()
            .collect();
        if let Some(v) = listeners.first().cloned() {
            rt.object_set(watcher, "__listener".into(), v);
        }
        let on = rt.object_get(watcher, "on");
        for listener in listeners {
            let _ = rt.call_function(
                on.clone(),
                Value::Object(watcher),
                vec![
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from("change"))),
                    listener,
                ],
            );
        }
        if let Some(Value::Object(signal)) = signal {
            rt.set_engine_sentinel(watcher, "__cruft_watcher_signal", Value::Object(signal));
            let abort_listener =
                make_callable_rooted(rt, "fs.watch abort", vec![watcher], move |rt, _args| {
                    close_watcher(rt, watcher, id);
                    Ok(Value::Undefined)
                });
            rt.set_engine_sentinel(
                watcher,
                "__cruft_watcher_abort_listener",
                Value::Object(abort_listener),
            );
            let add_event_listener = rt.object_get(signal, "addEventListener");
            if rt.is_callable(&add_event_listener) {
                let _ = rt.call_function(
                    add_event_listener,
                    Value::Object(signal),
                    vec![
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("abort"))),
                        Value::Object(abort_listener),
                    ],
                );
            }
            if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
                close_watcher(rt, watcher, id);
            }
        }
        register_method(rt, watcher, "close", |rt, _args| {
            let this = match rt.current_this() {
                Value::Object(id) => id,
                _ => return Ok(Value::Undefined),
            };
            if let Value::Number(wid) = rt.object_get(this, "__watch_id") {
                close_watcher(rt, this, wid as u64);
            }
            Ok(Value::Undefined)
        });
        register_method(rt, watcher, "ref", |rt, _args| {
            if let Value::Object(this) = rt.current_this() {
                if let Value::Number(id) = rt.object_get(this, "__watch_id") {
                    set_watcher_ref(rt, id as u64, true);
                }
            }
            Ok(rt.current_this())
        });
        register_method(rt, watcher, "unref", |rt, _args| {
            if let Value::Object(this) = rt.current_this() {
                if let Value::Number(id) = rt.object_get(this, "__watch_id") {
                    set_watcher_ref(rt, id as u64, false);
                }
            }
            Ok(rt.current_this())
        });
        Ok(Value::Object(watcher))
    });
    register_method_on_rooted_host(rt, fs, "watchFile", |rt, args| {
        require_watch_path_and_listener(rt, args)?;
        let path = arg_path_or_url(rt, args, 0);

        let mut interval_ms = 5007u64;
        let mut bigint = false;
        for a in args {
            if let Value::Object(id) = a {
                if rt.is_callable(a) {
                    continue;
                }
                if let Value::Number(n) = rt.object_get(*id, "interval") {
                    interval_ms = (n as u64).max(50);
                }
                bigint = matches!(rt.object_get(*id, "bigint"), Value::Boolean(true));
            }
        }
        let listeners: Vec<Value> = args
            .iter()
            .filter(|value| rt.is_callable(value))
            .cloned()
            .collect();
        let agent_id = rt.agent_id();
        let existing = WATCHERS.with(|watchers| {
            let mut watchers = watchers.borrow_mut();
            watchers
                .iter_mut()
                .find(|entry| {
                    entry.agent_id == agent_id && entry.stat_watcher && entry.path == path
                })
                .map(|entry| {
                    entry.listeners.extend(listeners.iter().cloned());
                    (entry.watcher_obj, entry.id)
                })
        });
        let (watcher, id) = match existing {
            Some((watcher, id)) => {
                let snapshot = WATCHERS.with(|watchers| {
                    watchers
                        .borrow()
                        .iter()
                        .find(|entry| entry.agent_id == agent_id && entry.id == id)
                        .map(|entry| {
                            (
                                entry.listeners.clone(),
                                entry.ignore.clone(),
                                entry.filename_encoding.clone(),
                            )
                        })
                });
                if let Some((listeners, ignore, filename_encoding)) = snapshot {
                    let entry = WatchEntry {
                        agent_id,
                        id,
                        path: String::new(),
                        listeners,
                        ignore,
                        filename_encoding,
                        recursive: false,
                        snapshot: BTreeMap::new(),
                        last_mtime: None,
                        last_size: None,
                        watcher_obj: watcher,
                        interval_ms: 0,
                        last_polled: std::time::Instant::now(),
                        stat_watcher: true,
                        stat_bigint: bigint,
                        stat_initial_pending: false,
                        native_events: None,
                        native_alive: None,
                        refed: true,
                    };
                    refresh_watcher_roots(rt, &entry);
                }
                (watcher, id)
            }
            None => {
                let watcher = rt.alloc_object(rusty_js_runtime::value::Object::new_ordinary());
                install_fs_emitter(rt, watcher);
                if let Some(v) = listeners.first().cloned() {
                    rt.object_set(watcher, "__listener".into(), v);
                }
                let id = register_watcher(
                    rt,
                    path,
                    listeners,
                    None,
                    None,
                    false,
                    watcher,
                    interval_ms,
                    true,
                    bigint,
                );
                rt.object_set(watcher, "__watch_id".into(), Value::Number(id as f64));
                (watcher, id)
            }
        };
        register_method(rt, watcher, "stop", |rt, _args| {
            let Value::Object(this) = rt.current_this() else {
                return Ok(Value::Undefined);
            };
            if matches!(
                rt.object_get(this, "__cruft_stat_watcher_stopped"),
                Value::Boolean(true)
            ) {
                return Ok(Value::Undefined);
            }
            rt.set_engine_sentinel(this, "__cruft_stat_watcher_stopped", Value::Boolean(true));
            if let Value::Number(id) = rt.object_get(this, "__watch_id") {
                unregister_watcher(rt, id as u64);
            }
            rt.enqueue_host_phase_rooted(
                HostEnqueuePhase::HostCompletionMacrotask,
                "fs.watchFile stop",
                vec![this],
                move |rt| {
                    fs_emit(rt, this, "stop", Vec::new());
                    Ok(())
                },
            );
            Ok(Value::Undefined)
        });
        register_method(rt, watcher, "ref", |rt, _args| {
            if let Value::Object(this) = rt.current_this() {
                if let Value::Number(id) = rt.object_get(this, "__watch_id") {
                    set_watcher_ref(rt, id as u64, true);
                }
            }
            Ok(rt.current_this())
        });
        register_method(rt, watcher, "unref", |rt, _args| {
            if let Value::Object(this) = rt.current_this() {
                if let Value::Number(id) = rt.object_get(this, "__watch_id") {
                    set_watcher_ref(rt, id as u64, false);
                }
            }
            Ok(rt.current_this())
        });
        Ok(Value::Object(watcher))
    });
    register_method_on_rooted_host(rt, fs, "unwatchFile", |rt, args| {
        let path = arg_path_or_url(rt, args, 0);
        if let Some(listener) = args.get(1) {
            remove_watchfile_listener(rt, &path, listener);
        } else {
            unregister_watchers_by_path(rt, &path);
        }
        Ok(Value::Undefined)
    });
    trace_startup_snapshot_fs_install_phase("fd_blob_watch", &mut phase_start);

    for cls in ["Stats", "Dirent", "Dir", "FileHandle"] {
        let n = cls.to_string();
        let stub = if cls == "Stats" {
            make_callable(rt, "Stats", |rt, args| {

                crate::process::emit_deprecation_warning_once(
                    rt,
                    "__cruft_dep0180_emitted",
                    "fs.Stats constructor is deprecated.",
                    "DEP0180",
                );
                let stats = new_object(rt);
                for (index, key) in [
                    "dev", "mode", "nlink", "uid", "gid", "rdev", "blksize", "ino", "size",
                    "blocks",
                ]
                .iter()
                .enumerate()
                {
                    rt.object_set(
                        stats,
                        (*key).into(),
                        args.get(index).cloned().unwrap_or(Value::Number(0.0)),
                    );
                }
                for (index, key) in ["atimeMs", "mtimeMs", "ctimeMs", "birthtimeMs"]
                    .iter()
                    .enumerate()
                {
                    rt.object_set(
                        stats,
                        (*key).into(),
                        args.get(index + 10).cloned().unwrap_or(Value::Number(0.0)),
                    );
                }
                Ok(Value::Object(stats))
            })
        } else if cls == "Dirent" {
            make_callable(rt, "Dirent", move |rt, args| {
                let name = match args.first() {
                    Some(Value::String(value)) => Value::String(value.clone()),
                    Some(Value::Object(value)) if rt.obj(*value).is_buffer => Value::Object(*value),
                    _ => Value::Undefined,
                };
                let type_code = match args.get(1) {
                    Some(Value::Number(value)) => *value as u32,
                    _ => 0,
                };
                let ifmt = match type_code {
                    1 => 0o100000,
                    2 => 0o040000,
                    3 => 0o120000,
                    4 => 0o010000,
                    5 => 0o140000,
                    6 => 0o020000,
                    7 => 0o060000,
                    _ => 0,
                };
                let dirent = new_object(rt);
                rt.object_set(dirent, "name".into(), name);
                if matches!(args.get(2), Some(Value::String(_) | Value::Object(_))) {
                    rt.object_set(
                        dirent,
                        "parentPath".into(),
                        match args.get(2).unwrap() {
                            Value::String(parent) => Value::String(parent.clone()),
                            Value::Object(parent) => Value::Object(*parent),
                            _ => Value::Undefined,
                        },
                    );
                }
                rt.obj_mut(dirent)
                    .set_own_internal("__dirent_type".into(), Value::Number(ifmt as f64));
                if let Value::Object(ctor) = rt.object_get(fs, "Dirent") {
                    if let Value::Object(proto) = rt.object_get(ctor, "prototype") {
                        rt.obj_mut(dirent).proto = Some(proto);
                    }
                }
                Ok(Value::Object(dirent))
            })
        } else {
            make_callable(rt, cls, move |_rt, _args| {
                Err(RuntimeError::TypeError(format!(
                    "fs.{}: class not constructable (Tier-Ω.5.P32.E1 stub)",
                    n
                )))
            })
        };

        let proto = new_object(rt);
        rt.object_set(proto, "constructor".into(), Value::Object(stub));
        if cls == "FileHandle" {
            rt.obj_mut(proto).set_own_internal_symbol(
                Rc::new("messaging_transfer_symbol".to_string()),
                Value::Undefined,
            );
            let fd_getter = make_callable(rt, "get fd", |rt, _args| {
                let Value::Object(this) = rt.current_this() else {
                    return Ok(Value::Undefined);
                };
                Ok(rt.object_get(this, "__cruft_fd"))
            });
            rt.obj_mut(proto).dict_mut().insert(
                PropertyKey::String("fd".into()),
                PropertyDescriptor {
                    value: Value::Undefined,
                    writable: false,
                    enumerable: false,
                    configurable: true,
                    getter: Some(Value::Object(fd_getter)),
                    setter: None,
                },
            );
        }
        if cls == "Dir" {
            let get_path = make_callable(rt, "get path", |rt, _args| {
                let Value::Object(this) = rt.current_this() else {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_THIS",
                        "Value of \"this\" must be of type Dir",
                    ));
                };
                match rt.object_get(this, "__entries") {
                    Value::Object(_) => Ok(rt.object_get(this, "path")),
                    _ => Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_THIS",
                        "Value of \"this\" must be of type Dir",
                    )),
                }
            });
            rt.obj_mut(proto).dict_mut().insert(
                PropertyKey::String("path".into()),
                PropertyDescriptor {
                    value: Value::Undefined,
                    writable: false,
                    enumerable: false,
                    configurable: true,
                    getter: Some(Value::Object(get_path)),
                    setter: None,
                },
            );
        }
        if cls == "Stats" || cls == "Dirent" {

            let is_dirent = cls == "Dirent";
            for (method, ifmt) in [
                ("isFile", 0o100000u32),
                ("isDirectory", 0o040000),
                ("isSymbolicLink", 0o120000),
                ("isBlockDevice", 0o060000),
                ("isCharacterDevice", 0o020000),
                ("isFIFO", 0o010000),
                ("isSocket", 0o140000),
            ] {
                register_method(rt, proto, method, move |rt, _a| {
                    let bits = if is_dirent {
                        dirent_current_type(rt)
                    } else {
                        stat_current_mode(rt)
                    };
                    Ok(Value::Boolean(bits & 0o170000 == ifmt))
                });
            }
        }
        rt.object_set(stub, "prototype".into(), Value::Object(proto));
        if cls == "FileHandle" {
            rt.set_engine_sentinel(fs, "__cruft_file_handle_ctor", Value::Object(stub));
        } else {
            rt.object_set(fs, cls.into(), Value::Object(stub));
        }
    }

    {
        let ctor = make_callable(rt, "BigIntStats", |rt, args| {
            let stats = zero_bigint_stat_object(rt);
            for (index, key) in [
                "dev",
                "mode",
                "nlink",
                "uid",
                "gid",
                "rdev",
                "blksize",
                "ino",
                "size",
                "blocks",
                "atimeMs",
                "mtimeMs",
                "ctimeMs",
                "birthtimeMs",
                "atimeNs",
                "mtimeNs",
                "ctimeNs",
                "birthtimeNs",
            ]
            .iter()
            .enumerate()
            {
                if let Some(value) = args.get(index) {
                    rt.object_set(stats, (*key).into(), value.clone());
                }
            }
            Ok(Value::Object(stats))
        });
        let proto = new_object(rt);
        rt.object_set(proto, "constructor".into(), Value::Object(ctor));
        for (method, ifmt) in [
            ("isFile", 0o100000u32),
            ("isDirectory", 0o040000),
            ("isSymbolicLink", 0o120000),
            ("isBlockDevice", 0o060000),
            ("isCharacterDevice", 0o020000),
            ("isFIFO", 0o010000),
            ("isSocket", 0o140000),
        ] {
            register_method(rt, proto, method, move |rt, _a| {
                Ok(Value::Boolean(stat_current_mode(rt) & 0o170000 == ifmt))
            });
        }
        rt.object_set(ctor, "prototype".into(), Value::Object(proto));
        rt.obj_mut(fs)
            .set_own_internal("__bigintstats_proto".into(), Value::Object(proto));
        rt.obj_mut(fs)
            .set_own_internal("__bigintstats_ctor".into(), Value::Object(ctor));
    }

    let to_unix = make_callable(rt, "_toUnixTimestamp", |rt, args| {
        let value = args.first().cloned().unwrap_or(Value::Undefined);
        let seconds = match value {
            Value::Number(n) if n.is_finite() => n,
            Value::String(s) => s
                .as_str()
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
                .ok_or_else(|| {
                    crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"time\" argument must be a finite number, string, or Date",
                    )
                })?,
            Value::Object(object) => match rt.object_get(object, "__date_ms") {
                Value::Number(ms) if ms.is_finite() => ms / 1000.0,
                _ => {
                    return Err(crate::node_stubs::node_code_error(
                        rt,
                        "TypeError",
                        "ERR_INVALID_ARG_TYPE",
                        "The \"time\" argument must be a finite number, string, or Date",
                    ))
                }
            },
            _ => {
                return Err(crate::node_stubs::node_code_error(
                    rt,
                    "TypeError",
                    "ERR_INVALID_ARG_TYPE",
                    "The \"time\" argument must be a finite number, string, or Date",
                ))
            }
        };
        Ok(Value::Number(seconds))
    });
    rt.object_set(fs, "_toUnixTimestamp".into(), Value::Object(to_unix));

    trace_startup_snapshot_fs_install_phase("classes", &mut phase_start);

    for cls in [
        "ReadStream",
        "WriteStream",
        "FileReadStream",
        "FileWriteStream",
        "Utf8Stream",
    ] {
        if !rt.is_callable(&rt.object_get(fs, cls)) {
            let c = make_callable(rt, cls, |rt, _a| Ok(rt.current_this()));
            let proto = new_object(rt);
            rt.object_set(proto, "constructor".into(), Value::Object(c));
            rt.object_set(c, "prototype".into(), Value::Object(proto));
            rt.object_set(fs, cls.to_string(), Value::Object(c));
        }
    }
    if !rt.is_callable(&rt.object_get(fs, "mkdtempDisposableSync")) {

        register_method_on_rooted_host(rt, fs, "mkdtempDisposableSync", |rt, args| {
            let fs_global = match rt.global_get("fs") {
                Value::Object(id) => id,
                _ => return Err(RuntimeError::TypeError("fs is unavailable".into())),
            };
            let mkdtemp = rt.object_get(fs_global, "mkdtempSync");
            let path = match rt.call_function(mkdtemp, Value::Object(fs_global), args.to_vec())? {
                Value::String(path) => path.as_str().to_string(),
                _ => {
                    return Err(RuntimeError::TypeError(
                        "mkdtempSync returned a non-path".into(),
                    ))
                }
            };
            let removal_path = if std::path::Path::new(&path).is_absolute() {
                path.clone()
            } else {
                std::env::current_dir()
                    .map(|cwd| cwd.join(&path).to_string_lossy().into_owned())
                    .map_err(|error| {
                        RuntimeError::TypeError(format!("mkdtempDisposableSync: {error}"))
                    })?
            };
            let resource = new_object(rt);
            rt.object_set(
                resource,
                "path".into(),
                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                    path.clone(),
                ))),
            );
            let remove_path = removal_path;
            let remove = make_callable(rt, "remove", move |rt, _args| {
                let fs_global = match rt.global_get("fs") {
                    Value::Object(id) => id,
                    _ => return Err(RuntimeError::TypeError("fs is unavailable".into())),
                };
                let rm = rt.object_get(fs_global, "rmSync");
                let options = new_object(rt);
                rt.object_set(options, "recursive".into(), Value::Boolean(true));
                rt.object_set(options, "force".into(), Value::Boolean(true));
                rt.call_function(
                    rm,
                    Value::Object(fs_global),
                    vec![
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                            remove_path.clone(),
                        ))),
                        Value::Object(options),
                    ],
                )
            });
            rt.object_set(resource, "remove".into(), Value::Object(remove));
            rt.object_set(resource, "@@dispose".into(), Value::Object(remove));
            if let Value::Object(symbol_ctor) = rt.global_get("Symbol") {
                if let Value::Symbol(dispose_symbol) = rt.object_get(symbol_ctor, "dispose") {
                    rt.obj_mut(resource).dict_mut().insert(
                        PropertyKey::Symbol(dispose_symbol),
                        PropertyDescriptor {
                            value: Value::Object(remove),
                            writable: true,
                            enumerable: false,
                            configurable: true,
                            getter: None,
                            setter: None,
                        },
                    );
                }
            }
            Ok(Value::Object(resource))
        });
    }

    if let Value::Object(promises) = rt.object_get(fs, "promises") {
        for name in [
            "access",
            "appendFile",
            "chmod",
            "chown",
            "close",
            "copyFile",
            "cp",
            "fdatasync",
            "fchmod",
            "fchown",
            "fsync",
            "fstat",
            "ftruncate",
            "futimes",
            "lchmod",
            "lchown",
            "link",
            "lstat",
            "lutimes",
            "mkdir",
            "mkdtemp",
            "open",
            "opendir",
            "read",
            "readFile",
            "readlink",
            "realpath",
            "rename",
            "rm",
            "rmdir",
            "statfs",
            "symlink",
            "truncate",
            "unlink",
            "utimes",
            "watch",
            "write",
            "writeFile",
            "glob",
        ] {
            let v = rt.object_get(fs, name);

            if rt.is_callable(&v) && !rt.is_callable(&rt.object_get(promises, name)) {

                let callback_entry = v;
                let promise_receiver = promises;
                register_method(rt, promises, name, move |rt, args| {
                    rt.call_function(
                        callback_entry.clone(),
                        Value::Object(promise_receiver),
                        args.to_vec(),
                    )
                });
            }
        }

        let callback_unlink = rt.object_get(fs, "unlink");
        register_method(rt, promises, "unlink", move |rt, args| {
            rt.call_function(
                callback_unlink.clone(),
                Value::Object(promises),
                args.to_vec(),
            )
        });
        let callback_rmdir = rt.object_get(fs, "rmdir");
        register_method(rt, promises, "rmdir", move |rt, args| {
            rt.call_function(
                callback_rmdir.clone(),
                Value::Object(promises),
                args.to_vec(),
            )
        });

        for name in [
            "access",
            "appendFile",
            "copyFile",
            "mkdir",
            "mkdtemp",
            "readlink",
            "rename",
            "rm",
        ] {
            let callback_entry = rt.object_get(fs, name);
            register_method(rt, promises, name, move |rt, args| {
                rt.call_function(
                    callback_entry.clone(),
                    Value::Object(promises),
                    args.to_vec(),
                )
            });
        }

        let callback_cp = rt.object_get(fs, "cp");
        register_method(rt, promises, "cp", move |rt, args| {
            if let Err(error) = required_cp_options(rt, args) {
                let promise = new_promise(rt);
                let reason = fs_error_from_runtime(rt, error);
                reject_promise(rt, promise, reason);
                return Ok(Value::Object(promise));
            }
            match rt.call_function(callback_cp.clone(), Value::Object(promises), args.to_vec()) {
                Ok(value) => Ok(value),
                Err(error) => {
                    let promise = new_promise(rt);
                    let reason = fs_error_from_runtime(rt, error);
                    reject_promise(rt, promise, reason);
                    Ok(Value::Object(promise))
                }
            }
        });
        #[cfg(not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd"
        )))]
        register_method(rt, promises, "lchmod", |rt, _args| {
            let promise = new_promise(rt);
            let error = fs_error_object_full(
                rt,
                "ERR_METHOD_NOT_IMPLEMENTED",
                "The lchmod() method is not implemented",
                None,
                None,
            );
            reject_promise(rt, promise, error);
            Ok(Value::Object(promise))
        });

        let glob_sync = rt.object_get(fs, "globSync");
        register_method(rt, promises, "glob", move |rt, args| {
            let matches = rt.call_function(glob_sync.clone(), Value::Object(fs), args.to_vec())?;
            let iter = new_object(rt);
            rt.set_engine_sentinel(iter, "__cruft_fsp_glob_matches", matches);
            rt.set_engine_sentinel(iter, "__cruft_fsp_glob_index", Value::Number(0.0));
            register_method(rt, iter, "next", |rt, _args| {
                let iter = match rt.current_this() {
                    Value::Object(iter) => iter,
                    _ => return Ok(Value::Undefined),
                };
                let matches = rt.object_get(iter, "__cruft_fsp_glob_matches");
                let index = match rt.object_get(iter, "__cruft_fsp_glob_index") {
                    Value::Number(index) => index as usize,
                    _ => 0,
                };
                let length = match matches {
                    Value::Object(matches) => rt.array_length(matches),
                    _ => 0,
                };
                let done = index >= length;
                let value = match matches {
                    Value::Object(matches) if !done => rt.object_get(matches, &index.to_string()),
                    _ => Value::Undefined,
                };
                if !done {
                    rt.set_engine_sentinel(
                        iter,
                        "__cruft_fsp_glob_index",
                        Value::Number((index + 1) as f64),
                    );
                }
                let promise = new_promise(rt);
                let result = fs_iterator_result(rt, value, done);
                resolve_promise(rt, promise, result);
                Ok(Value::Object(promise))
            });
            register_method(rt, iter, "return", |rt, _args| {
                let promise = new_promise(rt);
                let result = fs_iterator_result(rt, Value::Undefined, true);
                resolve_promise(rt, promise, result);
                Ok(Value::Object(promise))
            });
            register_method_internal(rt, iter, "@@asyncIterator", |rt, _args| {
                Ok(rt.current_this())
            });
            Ok(Value::Object(iter))
        });
        trace_startup_snapshot_fs_install_phase(
            "promise_projection.glob_bootstrap",
            &mut phase_start,
        );

        register_method(rt, promises, "open", |rt, args| {

            rt.materialize_lazy_global("ReadableStream");
            let p = new_promise(rt);
            let _promise_root = rt.push_temporary_value_roots(&[Value::Object(p)]);
            let fs_global = match rt.global_get("fs") {
                Value::Object(id) => id,
                _ => return Ok(Value::Object(p)),
            };
            let open_sync = rt.object_get(fs_global, "openSync");
            let fd_result = rt.call_function(open_sync, Value::Object(fs_global), args.to_vec());
            match fd_result {
                Ok(Value::Number(fd)) => {
                    let handle = new_object(rt);
                    let _handle_root = rt.push_temporary_value_roots(&[Value::Object(handle)]);
                    link_fs_class_prototype(rt, handle, "FileHandle");

                    install_fs_emitter(rt, handle);
                    rt.object_set(handle, "__cruft_fd".into(), Value::Number(fd));
                    rt.set_engine_sentinel(handle, "__cruft_file_handle__", Value::Boolean(true));

                    let fh_path = arg_path_or_url(rt, args, 0);
                    rt.object_set(
                        handle,
                        "__cruft_fh_path".into(),
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(fh_path))),
                    );
                    register_method(rt, handle, "stat", |rt, args| {
                        let this = match fh_current_handle(rt) {
                            Ok(handle) => handle,
                            Err(error) => {
                                let p = new_promise(rt);
                                fh_settle(rt, p, Err(error));
                                return Ok(Value::Object(p));
                            }
                        };
                        if fh_is_closed(rt) {
                            let p = new_promise(rt);
                            let error = fh_closed_error(rt, "fstat");
                            fh_settle(rt, p, Err(error));
                            return Ok(Value::Object(p));
                        }
                        let signal = fs_option_abort_signal(rt, args, 0)?;
                        let fd = rt.object_get(this, "__cruft_fd");
                        let fs_global = match rt.global_get("fs") {
                            Value::Object(id) => id,
                            _ => {
                                return Ok(dispatch_abortable_stat_result(
                                    rt,
                                    args,
                                    Ok(Value::Undefined),
                                    signal,
                                ))
                            }
                        };
                        let fstat_sync = rt.object_get(fs_global, "fstatSync");
                        let mut fstat_args = vec![fd];
                        fstat_args.extend_from_slice(args);
                        let result = match rt.call_function(
                            fstat_sync,
                            Value::Object(fs_global),
                            fstat_args,
                        ) {
                            Ok(v) => Ok(v),
                            Err(e) => {
                                let msg = match &e {
                                    RuntimeError::TypeError(m) => m.clone(),
                                    RuntimeError::RangeError(m) => m.clone(),
                                    RuntimeError::ReferenceError(m) => m.clone(),
                                    RuntimeError::Thrown(v) => format!("{:?}", v),
                                    _ => format!("{:?}", e),
                                };
                                Err(Value::String(Rc::new(
                                    rusty_js_runtime::value::JsString::from(msg),
                                )))
                            }
                        };
                        Ok(dispatch_abortable_stat_result(rt, args, result, signal))
                    });
                    register_method(rt, handle, "close", |rt, _args| {
                        let p = new_promise(rt);
                        fh_begin_operation(rt);
                        let this = match rt.current_this() {
                            Value::Object(this) => this,
                            _ => return Ok(Value::Object(p)),
                        };

                        if matches!(
                            rt.object_get(this, "__cruft_filehandle_closed"),
                            Value::Boolean(true)
                        ) {
                            resolve_promise(rt, p, Value::Undefined);
                            return Ok(Value::Object(p));
                        }
                        let fd = match rt.object_get(this, "__cruft_fd") {
                            fd => fd,
                        };
                        let fs_global = match rt.global_get("fs") {
                            Value::Object(id) => id,
                            _ => return Ok(Value::Object(p)),
                        };
                        let close_sync = rt.object_get(fs_global, "closeSync");
                        match rt.call_function(close_sync, Value::Object(fs_global), vec![fd]) {
                            Ok(v) => {
                                if let Value::Object(controller) =
                                    rt.object_get(this, "__cruft_filehandle_webstream_controller")
                                {
                                    let close = rt.object_get(controller, "close");
                                    if rt.is_callable(&close) {
                                        let _ = rt.call_function(
                                            close,
                                            Value::Object(controller),
                                            Vec::new(),
                                        );
                                    }
                                }
                                rt.object_set(this, "__cruft_fd".into(), Value::Number(-1.0));
                                rt.set_engine_sentinel(
                                    this,
                                    "__cruft_filehandle_closed",
                                    Value::Boolean(true),
                                );
                                resolve_promise(rt, p, v);
                                fs_emit(rt, this, "close", Vec::new());
                            }
                            Err(e) => {
                                fh_settle(rt, p, Err(e));
                            }
                        }
                        Ok(Value::Object(p))
                    });
                    let close = rt.object_get(handle, "close");
                    rt.object_set(handle, "@@asyncDispose".into(), close.clone());
                    if let Value::Object(symbol_ctor) = rt.global_get("Symbol") {
                        if let Value::Symbol(symbol) = rt.object_get(symbol_ctor, "asyncDispose") {
                            rt.obj_mut(handle).dict_mut().insert(
                                PropertyKey::Symbol(symbol),
                                PropertyDescriptor {
                                    value: close,
                                    writable: true,
                                    enumerable: false,
                                    configurable: true,
                                    getter: None,
                                    setter: None,
                                },
                            );
                        }
                    }
                    install_filehandle_methods(rt, handle);
                    resolve_promise(rt, p, Value::Object(handle));
                }
                Ok(v) => resolve_promise(rt, p, v),

                Err(RuntimeError::Thrown(v)) => {
                    reject_promise(rt, p, v);
                }
                Err(e) => {
                    let msg = match &e {
                        RuntimeError::TypeError(m) => m.clone(),
                        RuntimeError::RangeError(m) => m.clone(),
                        RuntimeError::ReferenceError(m) => m.clone(),
                        _ => format!("{:?}", e),
                    };
                    reject_promise(
                        rt,
                        p,
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(msg))),
                    );
                }
            }
            Ok(Value::Object(p))
        });

        {
            let raw_open = rt.object_get(promises, "open");
            let raw_read_file = rt.object_get(promises, "readFile");
            let raw_write_file = rt.object_get(promises, "writeFile");
            let raw_truncate = rt.object_get(promises, "truncate");
            let read_roots = path_close_roots(promises, &[raw_read_file.clone()]);
            let read_file = make_callable_rooted(
                rt,
                "fs.promises.readFile path lifecycle",
                read_roots,
                move |rt, args| {
                    if path_close_is_explicit_handle_or_fd(
                        rt,
                        args.first().unwrap_or(&Value::Undefined),
                    ) {
                        return rt.call_function(
                            raw_read_file.clone(),
                            Value::Object(promises),
                            args.to_vec(),
                        );
                    }

                    let path = arg_path_or_url(rt, args, 0);
                    if let Err(error) = check_fs(rt, caps::FsOp::Read(path.clone().into())) {
                        let out = new_promise(rt);
                        let reason = fs_error_from_runtime(rt, error);
                        reject_promise(rt, out, reason);
                        return Ok(Value::Object(out));
                    }

                    rt.call_function(
                        raw_read_file.clone(),
                        Value::Object(promises),
                        args.to_vec(),
                    )
                },
            );
            let write_open = raw_open.clone();
            let write_roots =
                path_close_roots(promises, &[raw_write_file.clone(), write_open.clone()]);
            let write_file = make_callable_rooted(
                rt,
                "fs.promises.writeFile path lifecycle",
                write_roots,
                move |rt, args| {
                    if path_close_is_explicit_handle_or_fd(
                        rt,
                        args.first().unwrap_or(&Value::Undefined),
                    ) {
                        return rt.call_function(
                            raw_write_file.clone(),
                            Value::Object(promises),
                            args.to_vec(),
                        );
                    }

                    let path = arg_path_or_url(rt, args, 0);
                    if let Err(error) = check_fs(rt, caps::FsOp::Write(path.clone().into())) {
                        let out = new_promise(rt);
                        let reason = fs_error_from_runtime(rt, error);
                        reject_promise(rt, out, reason);
                        return Ok(Value::Object(out));
                    }
                    let options = args.get(2).cloned().unwrap_or(Value::Undefined);
                    let (flags, mode) = match options {
                        Value::Object(options) => {
                            let flag = rt.object_get(options, "flag");
                            let mode = rt.object_get(options, "mode");
                            (
                                if matches!(flag, Value::Undefined) {
                                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                        "w",
                                    )))
                                } else {
                                    flag
                                },
                                mode,
                            )
                        }
                        _ => (
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from("w"))),
                            Value::Undefined,
                        ),
                    };
                    let data = match args.get(1) {
                        Some(Value::Object(view)) => match rt.typed_array_view_bytes(*view) {
                            Some(bytes) => {
                                crate::node_stubs::intrinsic_buffer_from_bytes(rt, &bytes)
                            }
                            None => Value::Object(*view),
                        },
                        Some(value) => value.clone(),
                        None => Value::Undefined,
                    };
                    path_close_run(
                        rt,
                        promises,
                        write_open.clone(),
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(path))),
                        flags,
                        mode,
                        PathCloseOperation::WriteFile,
                        vec![data, args.get(2).cloned().unwrap_or(Value::Undefined)],
                    )
                },
            );
            let truncate_roots =
                path_close_roots(promises, &[raw_truncate.clone(), raw_open.clone()]);
            let truncate_file = make_callable_rooted(
                rt,
                "fs.promises.truncate path lifecycle",
                truncate_roots,
                move |rt, args| {
                    if path_close_is_explicit_handle_or_fd(
                        rt,
                        args.first().unwrap_or(&Value::Undefined),
                    ) {
                        return rt.call_function(
                            raw_truncate.clone(),
                            Value::Object(promises),
                            args.to_vec(),
                        );
                    }
                    let path = arg_path_or_url(rt, args, 0);
                    if let Err(error) = check_fs(rt, caps::FsOp::Write(path.clone().into())) {
                        let out = new_promise(rt);
                        let reason = fs_error_from_runtime(rt, error);
                        reject_promise(rt, out, reason);
                        return Ok(Value::Object(out));
                    }
                    path_close_run(
                        rt,
                        promises,
                        raw_open.clone(),
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(path))),
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from("r+"))),
                        Value::Undefined,
                        PathCloseOperation::Truncate,
                        args.get(1..).unwrap_or_default().to_vec(),
                    )
                },
            );
            rt.object_set(promises, "readFile".into(), Value::Object(read_file));
            rt.object_set(promises, "writeFile".into(), Value::Object(write_file));
            rt.object_set(promises, "truncate".into(), Value::Object(truncate_file));
        }
        trace_startup_snapshot_fs_install_phase(
            "promise_projection.path_close_bootstrap",
            &mut phase_start,
        );

        register_method(rt, promises, "opendir", |rt, args| {
            let p = new_promise(rt);
            let path = match required_stat_path(rt, args, "opendir") {
                Ok(path) => path,
                Err(RuntimeError::Thrown(error)) => {
                    reject_promise(rt, p, error);
                    return Ok(Value::Object(p));
                }
                Err(error) => {
                    reject_promise(rt, p, fs_rejection_value(error));
                    return Ok(Value::Object(p));
                }
            };
            if let Err(error) = required_opendir_buffer_size(rt, args) {
                reject_promise(rt, p, fs_rejection_value(error));
                return Ok(Value::Object(p));
            }
            let recursive = match opendir_recursive_option(rt, args) {
                Ok(recursive) => recursive,
                Err(error) => {
                    reject_promise(rt, p, fs_rejection_value(error));
                    return Ok(Value::Object(p));
                }
            };
            if let Err(e) = check_fs(rt, caps::FsOp::List(path.clone().into())) {
                reject_promise(
                    rt,
                    p,
                    Value::String(Rc::new(rusty_js_runtime::value::JsString::from(match &e {
                        RuntimeError::TypeError(m) => m.clone(),
                        RuntimeError::RangeError(m) => m.clone(),
                        RuntimeError::ReferenceError(m) => m.clone(),
                        RuntimeError::Thrown(v) => format!("{:?}", v),
                        _ => format!("{:?}", e),
                    }))),
                );
                return Ok(Value::Object(p));
            }
            match dir_object(rt, path, recursive) {
                Ok(dir) => resolve_promise(rt, p, Value::Object(dir)),
                Err(e) => {
                    let msg = match &e {
                        RuntimeError::TypeError(m) => m.clone(),
                        RuntimeError::RangeError(m) => m.clone(),
                        RuntimeError::ReferenceError(m) => m.clone(),
                        RuntimeError::Thrown(v) => format!("{:?}", v),
                        _ => format!("{:?}", e),
                    };
                    reject_promise(
                        rt,
                        p,
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(msg))),
                    );
                }
            }
            Ok(Value::Object(p))
        });

        let c = rt.object_get(fs, "constants");
        rt.object_set(promises, "constants".into(), c);
        for (async_name, sync_name) in [("readv", "readvSync"), ("writev", "writevSync")] {
            let key = sync_name.to_string();
            register_method(rt, promises, async_name, move |rt, args| {
                let p = new_promise(rt);
                let fs_global = match rt.global_get("fs") {
                    Value::Object(id) => id,
                    _ => return Ok(Value::Object(p)),
                };
                let sync_fn = rt.object_get(fs_global, &key);
                let mut argv: Vec<Value> = args.to_vec();
                normalize_filehandle_fd_arg(rt, &mut argv);
                match rt.call_function(sync_fn, Value::Object(fs_global), argv) {
                    Ok(v) => resolve_promise(rt, p, v),
                    Err(e) => {
                        let msg = match &e {
                            RuntimeError::TypeError(m) => m.clone(),
                            RuntimeError::RangeError(m) => m.clone(),
                            RuntimeError::ReferenceError(m) => m.clone(),
                            RuntimeError::Thrown(v) => format!("{:?}", v),
                            _ => format!("{:?}", e),
                        };
                        reject_promise(
                            rt,
                            p,
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(msg))),
                        );
                    }
                }
                Ok(Value::Object(p))
            });
        }

        register_method(rt, promises, "mkdtempDisposable", |rt, args| {
            let p = new_promise(rt);
            let fsg = match rt.global_get("fs") {
                Value::Object(i) => i,
                _ => return Ok(Value::Object(p)),
            };
            let mk = rt.object_get(fsg, "mkdtempDisposableSync");
            match rt.call_function(mk, Value::Undefined, args.to_vec()) {
                Ok(Value::Object(sync_resource)) => {
                    let resource = new_object(rt);
                    let path = rt.object_get(sync_resource, "path");
                    rt.object_set(resource, "path".into(), path);

                    rt.set_engine_sentinel(
                        resource,
                        "__cruft_mkdtemp_disposable_sync_resource",
                        Value::Object(sync_resource),
                    );
                    register_method(rt, resource, "remove", |rt, _args| {
                        let remove_promise = new_promise(rt);
                        let sync_resource = match rt.current_this() {
                            Value::Object(resource) => match rt
                                .object_get(resource, "__cruft_mkdtemp_disposable_sync_resource")
                            {
                                Value::Object(sync_resource) => sync_resource,
                                _ => return Ok(Value::Object(remove_promise)),
                            },
                            _ => return Ok(Value::Object(remove_promise)),
                        };
                        let sync_remove = rt.object_get(sync_resource, "remove");
                        match rt.call_function(
                            sync_remove,
                            Value::Object(sync_resource),
                            Vec::new(),
                        ) {
                            Ok(value) => resolve_promise(rt, remove_promise, value),
                            Err(error) => {
                                let message = match &error {
                                    RuntimeError::TypeError(message)
                                    | RuntimeError::RangeError(message)
                                    | RuntimeError::ReferenceError(message) => message.clone(),
                                    RuntimeError::Thrown(value) => {
                                        reject_promise(rt, remove_promise, value.clone());
                                        return Ok(Value::Object(remove_promise));
                                    }
                                    _ => format!("{error:?}"),
                                };
                                reject_promise(
                                    rt,
                                    remove_promise,
                                    Value::String(Rc::new(
                                        rusty_js_runtime::value::JsString::from(message),
                                    )),
                                );
                            }
                        }
                        Ok(Value::Object(remove_promise))
                    });
                    let async_remove = rt.object_get(resource, "remove");
                    rt.object_set(resource, "@@asyncDispose".into(), async_remove.clone());
                    if let Value::Object(symbol_ctor) = rt.global_get("Symbol") {
                        if let Value::Symbol(dispose_symbol) =
                            rt.object_get(symbol_ctor, "asyncDispose")
                        {
                            rt.obj_mut(resource).dict_mut().insert(
                                PropertyKey::Symbol(dispose_symbol),
                                PropertyDescriptor {
                                    value: async_remove,
                                    writable: true,
                                    enumerable: false,
                                    configurable: true,
                                    getter: None,
                                    setter: None,
                                },
                            );
                        }
                    }
                    resolve_promise(rt, p, Value::Object(resource));
                }
                Ok(value) => resolve_promise(rt, p, value),
                Err(e) => {
                    let msg = match &e {
                        RuntimeError::TypeError(m) => m.clone(),
                        RuntimeError::RangeError(m) => m.clone(),
                        RuntimeError::ReferenceError(m) => m.clone(),
                        RuntimeError::Thrown(v) => format!("{:?}", v),
                        _ => format!("{:?}", e),
                    };
                    reject_promise(
                        rt,
                        p,
                        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(msg))),
                    );
                }
            }
            Ok(Value::Object(p))
        });

        register_method(rt, promises, "watch", |rt, args| {
            validate_promises_watch_args(rt, args)?;
            let fs_global = match rt.global_get("fs") {
                Value::Object(id) => id,
                _ => return Ok(Value::Undefined),
            };
            let callback_watch = rt.object_get(fs_global, "watch");
            let watcher =
                rt.call_function(callback_watch, Value::Object(fs_global), args.to_vec())?;
            let Value::Object(watcher) = watcher else {
                return Ok(watcher);
            };
            let iter = rt.alloc_object(rusty_js_runtime::value::Object::new_ordinary());
            let queue = rt.alloc_object(rusty_js_runtime::value::Object::new_array());
            rt.object_set(queue, "length".into(), Value::Number(0.0));
            rt.set_engine_sentinel(iter, "__cruft_fsp_watch_queue", Value::Object(queue));
            rt.set_engine_sentinel(iter, "__cruft_fsp_watch_watcher", Value::Object(watcher));
            rt.set_engine_sentinel(watcher, "__cruft_fsp_watch_iterator", Value::Object(iter));

            let on_change = make_callable(rt, "fs.promises.watch change", move |rt, args| {
                fs_watch_iterator_push(
                    rt,
                    iter,
                    args.first().cloned().unwrap_or(Value::Undefined),
                    args.get(1).cloned().unwrap_or(Value::Undefined),
                );
                Ok(Value::Undefined)
            });
            let on_close = make_callable(rt, "fs.promises.watch close", move |rt, _args| {
                fs_watch_iterator_finish(rt, iter);
                Ok(Value::Undefined)
            });
            let on = rt.object_get(watcher, "on");
            if rt.is_callable(&on) {
                for (event, listener) in [("change", on_change), ("close", on_close)] {
                    let _ = rt.call_function(
                        on.clone(),
                        Value::Object(watcher),
                        vec![
                            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(event))),
                            Value::Object(listener),
                        ],
                    );
                }
            }
            if let Some(Value::Object(options)) = args.get(1) {
                if let Value::Object(signal) = read_stream_option(rt, *options, "signal")? {
                    let abort_listener = make_callable_rooted(
                        rt,
                        "fs.promises.watch abort",
                        vec![iter, watcher],
                        move |rt, _args| {
                            fs_watch_iterator_abort(rt, iter, rt.object_get(signal, "reason"));
                            let close = rt.object_get(watcher, "close");
                            if rt.is_callable(&close) {
                                let _ = rt.call_function(close, Value::Object(watcher), Vec::new());
                            }
                            Ok(Value::Undefined)
                        },
                    );
                    rt.set_engine_sentinel(
                        iter,
                        "__cruft_fsp_watch_abort_listener",
                        Value::Object(abort_listener),
                    );
                    let add_event_listener = rt.object_get(signal, "addEventListener");
                    if rt.is_callable(&add_event_listener) {
                        let _ = rt.call_function(
                            add_event_listener,
                            Value::Object(signal),
                            vec![
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    "abort",
                                ))),
                                Value::Object(abort_listener),
                            ],
                        );
                    }
                    if matches!(rt.object_get(signal, "aborted"), Value::Boolean(true)) {
                        fs_watch_iterator_abort(rt, iter, rt.object_get(signal, "reason"));
                    }
                }
            }
            register_method(rt, iter, "next", |rt, _args| {
                let promise = new_promise(rt);
                let Value::Object(iter) = rt.current_this() else {
                    return Ok(Value::Object(promise));
                };
                if let error @ (Value::Object(_) | Value::String(_)) =
                    rt.object_get(iter, "__cruft_fsp_watch_error")
                {
                    reject_promise(rt, promise, error);
                } else if let Some(record) = fs_watch_iterator_take(rt, iter) {
                    let result = fs_iterator_result(rt, record, false);
                    resolve_promise(rt, promise, result);
                } else if matches!(
                    rt.object_get(iter, "__cruft_fsp_watch_done"),
                    Value::Boolean(true)
                ) {
                    let result = fs_iterator_result(rt, Value::Undefined, true);
                    resolve_promise(rt, promise, result);
                } else {
                    rt.set_engine_sentinel(
                        iter,
                        "__cruft_fsp_watch_waiter",
                        Value::Object(promise),
                    );
                }
                Ok(Value::Object(promise))
            });
            register_method(rt, iter, "return", |rt, _args| {
                let promise = new_promise(rt);
                if let Value::Object(iter) = rt.current_this() {
                    fs_watch_iterator_finish(rt, iter);
                    if let Value::Object(watcher) = rt.object_get(iter, "__cruft_fsp_watch_watcher")
                    {
                        let close = rt.object_get(watcher, "close");
                        if rt.is_callable(&close) {
                            let _ = rt.call_function(close, Value::Object(watcher), Vec::new());
                        }
                    }
                }
                let result = fs_iterator_result(rt, Value::Undefined, true);
                resolve_promise(rt, promise, result);
                Ok(Value::Object(promise))
            });
            register_method_internal(rt, iter, "@@asyncIterator", |rt, _args| {
                Ok(rt.current_this())
            });
            Ok(Value::Object(iter))
        });

        for (name, read) in [
            ("readFile", true),
            ("writeFile", false),
            ("truncate", false),
        ] {
            wrap_fs_permission_promise_path_mouth(rt, promises, name, read);
        }
        rt.define_global_property("fs_promises", Value::Object(promises));
    }

    trace_startup_snapshot_fs_install_phase("promise_projection.remaining", &mut phase_start);

    for (name, encoding_index) in [
        ("readFile", 1),
        ("readFileSync", 1),
        ("readdir", 1),
        ("readdirSync", 1),
        ("readlink", 1),
        ("readlinkSync", 1),
        ("writeFile", 2),
        ("writeFileSync", 2),
        ("appendFile", 2),
        ("appendFileSync", 2),
        ("watch", 1),
        ("realpath", 1),
        ("realpathSync", 1),
        ("mkdtemp", 1),
        ("mkdtempSync", 1),
        ("createReadStream", 1),
        ("createWriteStream", 1),
    ] {
        wrap_fs_encoding_mouth(rt, fs, name, encoding_index);
    }

    for name in [
        "access",
        "appendFile",
        "chown",
        "copyFile",
        "lchown",
        "link",
        "lstat",
        "mkdtemp",
        "open",
        "opendir",
        "readFile",
        "readdir",
        "rename",
        "stat",
        "statfs",
        "symlink",
        "unlink",
        "writeFile",
    ] {
        wrap_fs_permission_async_mouth(rt, fs, name, false);
    }

    if crate::node_stubs::trace_event_category_enabled("node.fs.async")
        || crate::node_stubs::trace_event_category_enabled("node.fs_dir.async")
    {
        for (name, uv_name) in [
            ("access", &["access"]),
            ("chmod", &["chmod"]),
            ("chown", &["chown"]),
            ("close", &["close"]),
            ("copyFile", &["copyfile"]),
            ("fchmod", &["fchmod"]),
            ("fchown", &["fchown"]),
            ("fdatasync", &["fdatasync"]),
            ("fstat", &["fstat"]),
            ("fsync", &["fsync"]),
            ("ftruncate", &["ftruncate"]),
            ("futimes", &["futime"]),
            ("lutimes", &["lutime"]),
            ("lchown", &["lchown"]),
            ("link", &["link"]),
            ("lstat", &["lstat"]),
            ("mkdir", &["mkdir"]),
            ("mkdtemp", &["mkdtemp"]),
            ("open", &["open"]),
            ("read", &["read"]),
            ("readdir", &["scandir"]),
            ("opendir", &["opendir"]),
            ("realpath", &["realpath"]),
            ("rename", &["rename"]),
            ("rmdir", &["rmdir"]),
            ("stat", &["stat"]),
            ("unlink", &["unlink"]),
            ("utimes", &["utime"]),
            ("write", &["write"]),
            ("symlink", &["symlink"]),
            ("readlink", &["readlink"]),
        ] {
            wrap_fs_trace_async_mouth(rt, fs, name, uv_name);
        }

        wrap_fs_trace_async_mouth(rt, fs, "writeFile", &["open", "write", "close"]);
        wrap_fs_trace_async_mouth(rt, fs, "readFile", &["open", "fstat", "read", "close"]);
    }

    for (name, native_key) in [
        ("realpath", "__cruft_fs_realpath_native"),
        ("realpathSync", "__cruft_fs_realpath_sync_native"),
    ] {
        if let (Value::Object(entry), Value::Object(native)) =
            (rt.object_get(fs, name), rt.global_get(native_key))
        {
            rt.object_set(entry, "native".into(), Value::Object(native));
        }
    }

    if crate::node_stubs::trace_event_category_enabled("node.fs.async") {
        if let Value::Object(realpath) = rt.object_get(fs, "realpath") {
            wrap_fs_trace_async_mouth(rt, realpath, "native", &["realpath"]);
        }
    }

    for (name, proto_key, write) in [
        ("ReadStream", "__cruft_fs_readstream_proto", false),
        ("WriteStream", "__cruft_fs_writestream_proto", true),
    ] {
        let prior = rt.object_get(fs, name);
        let prior_proto = match prior {
            Value::Object(id) => rt.object_get(id, "prototype"),
            _ => Value::Undefined,
        };
        let ctor = make_callable(rt, name, move |rt, args| {
            validate_fs_encoding_arg(rt, args, 1, name)?;
            let path = required_stat_path(rt, args, name)?;
            if write {
                check_fs(rt, caps::FsOp::Write(path.clone().into()))?;
                Ok(Value::Object(make_write_stream(
                    rt,
                    Some(path),
                    args.get(1).cloned(),
                )?))
            } else {
                check_fs(rt, caps::FsOp::Read(path.clone().into()))?;
                Ok(Value::Object(make_read_stream(
                    rt,
                    path,
                    args.get(1).cloned(),
                )?))
            }
        });
        if matches!(prior_proto, Value::Object(_)) {
            rt.set_own_frozen_property(ctor, "prototype".into(), prior_proto);
        }
        rt.object_set(fs, name.into(), Value::Object(ctor));
        let _ = proto_key;
    }

    for name in [
        "access",
        "accessSync",
        "appendFile",
        "appendFileSync",
        "chmod",
        "chmodSync",
        "chown",
        "chownSync",
        "lchmod",
        "lchmodSync",
        "lchown",
        "lchownSync",
        "copyFile",
        "copyFileSync",
        "cp",
        "cpSync",
        "link",
        "linkSync",
        "lstat",
        "lstatSync",
        "mkdir",
        "mkdirSync",
        "mkdtemp",
        "mkdtempSync",
        "open",
        "openSync",
        "readFile",
        "readFileSync",
        "readdir",
        "readdirSync",
        "readlink",
        "readlinkSync",
        "realpath",
        "realpathSync",
        "rename",
        "renameSync",
        "rm",
        "rmSync",
        "rmdir",
        "rmdirSync",
        "stat",
        "statSync",
        "symlink",
        "symlinkSync",
        "truncate",
        "truncateSync",
        "unlink",
        "unlinkSync",
        "unwatchFile",
        "utimes",
        "utimesSync",
        "watch",
        "watchFile",
        "writeFile",
        "writeFileSync",
        "createReadStream",
        "createWriteStream",
    ] {
        let prior = rt.object_get(fs, name);
        if !rt.is_callable(&prior) {
            continue;
        }
        let name_owned = name.to_string();
        let path_indices = if matches!(
            name,
            "copyFile"
                | "copyFileSync"
                | "link"
                | "linkSync"
                | "rename"
                | "renameSync"
                | "symlink"
                | "symlinkSync"
        ) {
            vec![0usize, 1]
        } else {
            vec![0usize]
        };
        let roots = match prior {
            Value::Object(id) => vec![id],
            _ => Vec::new(),
        };
        let native = match &prior {
            Value::Object(id) => rt.object_get(*id, "native"),
            _ => Value::Undefined,
        };
        let wrapper = make_callable_rooted(rt, name, roots, move |rt, args| {
            for index in &path_indices {
                validate_file_url_path_utf8(rt, args, *index)?;
                reject_nul_fs_path(rt, args, *index)?;
            }
            rt.call_function(prior.clone(), rt.current_this(), args.to_vec())
        });
        if !matches!(native, Value::Undefined) {
            rt.object_set(wrapper, "native".into(), native);
        }
        rt.object_set(fs, name_owned.into(), Value::Object(wrapper));
    }

    for (name, trace_name) in [
        ("accessSync", "fs.sync.access"),
        ("chmodSync", "fs.sync.chmod"),
        ("chownSync", "fs.sync.chown"),
        ("closeSync", "fs.sync.close"),
        ("copyFileSync", "fs.sync.copyfile"),
        ("fchmodSync", "fs.sync.fchmod"),
        ("fchownSync", "fs.sync.fchown"),
        ("fdatasyncSync", "fs.sync.fdatasync"),
        ("fstatSync", "fs.sync.fstat"),
        ("fsyncSync", "fs.sync.fsync"),
        ("ftruncateSync", "fs.sync.ftruncate"),
        ("futimesSync", "fs.sync.futimes"),
        ("lchownSync", "fs.sync.lchown"),
        ("linkSync", "fs.sync.link"),
        ("lstatSync", "fs.sync.lstat"),
        ("mkdirSync", "fs.sync.mkdir"),
        ("mkdtempSync", "fs.sync.mkdtemp"),
        ("openSync", "fs.sync.open"),
        ("readFileSync", "fs.sync.read"),
        ("readdirSync", "fs.sync.readdir"),
        ("realpathSync", "fs.sync.realpath"),
        ("renameSync", "fs.sync.rename"),
        ("rmdirSync", "fs.sync.rmdir"),
        ("statSync", "fs.sync.stat"),
        ("unlinkSync", "fs.sync.unlink"),
        ("utimesSync", "fs.sync.utimes"),
        ("writeFileSync", "fs.sync.write"),
        ("symlinkSync", "fs.sync.symlink"),
        ("readlinkSync", "fs.sync.readlink"),
    ] {
        let prior = rt.object_get(fs, name);
        if !rt.is_callable(&prior) {
            continue;
        }
        let roots = match prior {
            Value::Object(id) => vec![id],
            _ => Vec::new(),
        };
        let native = match &prior {
            Value::Object(id) => rt.object_get(*id, "native"),
            _ => Value::Undefined,
        };
        let trace_name = trace_name.to_string();
        let native_trace_name = trace_name.clone();
        let wrapper = make_callable_rooted(rt, name, roots, move |rt, args| {
            let value = rt.call_function(prior.clone(), rt.current_this(), args.to_vec())?;

            if trace_name == "fs.sync.read" {
                crate::node_stubs::emit_trace_fs_sync_event("fs.sync.fstat");
            }
            crate::node_stubs::emit_trace_fs_sync_event(&trace_name);
            Ok(value)
        });
        if name == "realpathSync" && rt.is_callable(&native) {

            let native_roots = match native {
                Value::Object(id) => vec![id],
                _ => Vec::new(),
            };
            let native_entry = native.clone();
            let native_trace = native_trace_name.clone();
            let native_wrapper =
                make_callable_rooted(rt, "realpathSync.native", native_roots, move |rt, args| {
                    let value =
                        rt.call_function(native_entry.clone(), rt.current_this(), args.to_vec())?;
                    crate::node_stubs::emit_trace_fs_sync_event(&native_trace);
                    Ok(value)
                });
            rt.object_set(wrapper, "native".into(), Value::Object(native_wrapper));
        } else if !matches!(native, Value::Undefined) {
            rt.object_set(wrapper, "native".into(), native);
        }
        rt.object_set(fs, name.into(), Value::Object(wrapper));
    }
    rt.define_global_property("fs", Value::Object(fs));
    trace_startup_snapshot_fs_install_phase("decorators", &mut phase_start);
}

fn build_file_backed_blob(
    rt: &mut rusty_js_runtime::Runtime,
    path: String,
    meta: &std::fs::Metadata,
    mime: String,
) -> rusty_js_runtime::value::ObjectRef {
    use rusty_js_runtime::value::Object as RObj;
    rt.materialize_lazy_global("Blob");
    let proto = match rt.global_get("Blob") {
        Value::Object(ctor) => match rt.object_get(ctor, "prototype") {
            Value::Object(proto) => Some(proto),
            _ => None,
        },
        _ => None,
    };
    let mut obj = RObj::new_ordinary();
    obj.proto = proto;
    let blob = rt.alloc_object(obj);
    let len = meta.len();
    rt.object_set(
        blob,
        "__blob_bytes".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(""))),
    );
    rt.object_set(
        blob,
        "__blob_type".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(mime))),
    );
    let chunks = rt.alloc_object(RObj::new_array());
    rt.object_set(chunks, "length".into(), Value::Number(0.0));
    rt.object_set(blob, "__blob_chunks".into(), Value::Object(chunks));
    rt.object_set(
        blob,
        "__blob_file_path".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(path))),
    );
    rt.object_set(blob, "__blob_file_len".into(), Value::Number(len as f64));
    rt.object_set(
        blob,
        "__blob_file_mtime_ns".into(),
        Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            file_mtime_ns(meta),
        ))),
    );
    rt.object_set(blob, "__blob_file_start".into(), Value::Number(0.0));
    rt.object_set(blob, "__blob_file_end".into(), Value::Number(len as f64));
    blob
}

fn file_mtime_ns(meta: &std::fs::Metadata) -> String {
    meta.modified()
        .ok()
        .and_then(|mtime| mtime.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos().to_string())
        .unwrap_or_default()
}

fn glob_excluded(
    rt: &mut Runtime,
    exclude: Option<ObjectRef>,
    rel: &str,
) -> Result<bool, RuntimeError> {
    let Some(func) = exclude else {
        return Ok(false);
    };
    let v = rt.call_function(
        Value::Object(func),
        Value::Undefined,
        vec![Value::String(Rc::new(
            rusty_js_runtime::value::JsString::from(rel.to_string()),
        ))],
    )?;
    Ok(matches!(v, Value::Boolean(true)))
}

fn glob_walk(
    rt: &mut Runtime,
    start_dir: &str,
    pattern: &str,
    exclude: Option<ObjectRef>,
    out: &mut Vec<String>,
) -> Result<(), RuntimeError> {

    let segs: Vec<&str> = pattern
        .split('/')
        .filter(|segment| !segment.is_empty() && *segment != ".")
        .collect();
    fn walk(
        rt: &mut Runtime,
        cur: &std::path::Path,
        rel: &str,
        segs: &[&str],
        exclude: Option<ObjectRef>,
        out: &mut Vec<String>,
    ) -> Result<(), RuntimeError> {
        if segs.is_empty() {
            out.push(rel.to_string());
            return Ok(());
        }
        let seg = segs[0];
        let rest = &segs[1..];
        if seg == "**" {

            walk(rt, cur, rel, rest, exclude, out)?;
            if let Ok(read) = std::fs::read_dir(cur) {
                for entry in read.flatten() {
                    if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        let new_rel = if rel.is_empty() {
                            name.clone()
                        } else {
                            format!("{}/{}", rel, name)
                        };
                        if glob_excluded(rt, exclude, &new_rel)? {
                            continue;
                        }
                        walk(rt, &entry.path(), &new_rel, segs, exclude, out)?;
                    }
                }
            }
            return Ok(());
        }
        if let Ok(read) = std::fs::read_dir(cur) {
            for entry in read.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if glob_match(seg, &name) {
                    let new_rel = if rel.is_empty() {
                        name.clone()
                    } else {
                        format!("{}/{}", rel, name)
                    };
                    if glob_excluded(rt, exclude, &new_rel)? {
                        continue;
                    }
                    if rest.is_empty() {
                        out.push(new_rel);
                    } else if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                        walk(rt, &entry.path(), &new_rel, rest, exclude, out)?;
                    }
                }
            }
        }
        Ok(())
    }
    walk(rt, std::path::Path::new(start_dir), "", &segs, exclude, out)
}

fn glob_match(pattern: &str, name: &str) -> bool {
    let pat: Vec<char> = pattern.chars().collect();
    let txt: Vec<char> = name.chars().collect();
    fn rec(p: &[char], t: &[char]) -> bool {
        if p.is_empty() {
            return t.is_empty();
        }
        match p[0] {
            '*' => {

                if rec(&p[1..], t) {
                    return true;
                }
                if !t.is_empty() && rec(p, &t[1..]) {
                    return true;
                }
                false
            }
            '?' => !t.is_empty() && rec(&p[1..], &t[1..]),
            c => !t.is_empty() && t[0] == c && rec(&p[1..], &t[1..]),
        }
    }
    rec(&pat, &txt)
}

fn cp_walk(
    rt: &mut Runtime,
    src: &std::path::Path,
    dst: &std::path::Path,
    recursive: bool,
    filter: Option<&Value>,
    force: bool,
    error_on_exist: bool,
    dereference: bool,
    verbatim_symlinks: bool,
    preserve_timestamps: bool,
) -> Result<(), RuntimeError> {
    if let Some(filter) = filter {
        let src_v = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            src.to_string_lossy().to_string(),
        )));
        let dst_v = Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
            dst.to_string_lossy().to_string(),
        )));
        let result = rt.call_function(filter.clone(), Value::Undefined, vec![src_v, dst_v])?;
        if matches!(
            result,
            Value::Object(id)
                if matches!(rt.obj(id).internal_kind, rusty_js_runtime::value::InternalKind::Promise(_))
        ) {
            return Err(crate::node_stubs::node_code_error(
                rt,
                "TypeError",
                "ERR_INVALID_RETURN_VALUE",
                "The filter function must return a boolean value",
            ));
        }
        let accept = rusty_js_runtime::abstract_ops::to_boolean(&result);
        if !accept {
            return Ok(());
        }
    }
    let md = std::fs::symlink_metadata(src)
        .map_err(|e| fs_throw(rt, "cp", &src.to_string_lossy(), e))?;
    #[cfg(unix)]
    if std::os::unix::fs::FileTypeExt::is_socket(&md.file_type()) {
        return Err(RuntimeError::Thrown(fs_error_object_full(
            rt,
            "ERR_FS_CP_SOCKET",
            "Cannot copy a socket file",
            Some("cp"),
            Some(&src.to_string_lossy()),
        )));
    }
    if md.file_type().is_symlink() {
        let target =
            std::fs::read_link(src).map_err(|e| RuntimeError::TypeError(format!("cpSync: {e}")))?;
        if dereference {
            let resolved = if target.is_absolute() {
                target
            } else {
                src.parent()
                    .unwrap_or_else(|| std::path::Path::new("."))
                    .join(target)
            };
            return cp_walk(
                rt,
                &resolved,
                dst,
                recursive,
                filter,
                force,
                error_on_exist,
                dereference,
                verbatim_symlinks,
                preserve_timestamps,
            );
        }
        if let Ok(destination_metadata) = std::fs::symlink_metadata(dst) {
            if !destination_metadata.file_type().is_symlink() {
                return Err(fs_throw(
                    rt,
                    "cp",
                    &dst.to_string_lossy(),
                    std::io::Error::from(std::io::ErrorKind::AlreadyExists),
                ));
            }
            if !force {
                if error_on_exist {
                    return Err(RuntimeError::Thrown(fs_error_object_full(
                        rt,
                        "ERR_FS_CP_EEXIST",
                        "File already exists",
                        Some("cp"),
                        Some(&dst.to_string_lossy()),
                    )));
                }
                return Ok(());
            }
            std::fs::remove_file(dst)
                .map_err(|e| RuntimeError::TypeError(format!("cpSync: {e}")))?;
        }
        #[cfg(unix)]
        {
            let link_target = if verbatim_symlinks || target.is_absolute() {
                target
            } else {
                src.parent()
                    .unwrap_or_else(|| std::path::Path::new("."))
                    .join(target)
            };
            std::os::unix::fs::symlink(link_target, dst)
                .map_err(|e| RuntimeError::TypeError(format!("cpSync: {e}")))?;
            return Ok(());
        }
        #[cfg(not(unix))]
        let _ = verbatim_symlinks;
    }

    if !dereference
        && std::fs::symlink_metadata(dst)
            .map(|metadata| metadata.file_type().is_symlink())
            .unwrap_or(false)
    {
        std::fs::remove_file(dst).map_err(|e| RuntimeError::TypeError(format!("cpSync: {e}")))?;
    }
    if md.is_dir() {
        if !recursive {
            return Err(RuntimeError::TypeError(
                "cpSync: source is a directory and recursive is not set".into(),
            ));
        }

        let destination_existed = std::fs::symlink_metadata(dst).is_ok();
        let _ = std::fs::create_dir_all(dst);
        let entries = std::fs::read_dir(src)
            .map_err(|e| fs_throw(rt, "cp", &src.to_string_lossy(), e))?
            .filter_map(|e| e.ok())
            .map(|e| (e.path(), dst.join(e.file_name())))
            .collect::<Vec<_>>();
        for (from, to) in entries {
            cp_walk(
                rt,
                &from,
                &to,
                recursive,
                filter,
                force,
                error_on_exist,
                dereference,
                verbatim_symlinks,
                preserve_timestamps,
            )?;
        }
        if preserve_timestamps {
            cp_preserve_times(src, dst, &md)?;
        }

        #[cfg(unix)]
        if !destination_existed {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(
                dst,
                std::fs::Permissions::from_mode(md.permissions().mode()),
            )
            .map_err(|e| fs_throw(rt, "cp", &dst.to_string_lossy(), e))?;
        }
        Ok(())
    } else {
        if dst.exists() && !force {
            if error_on_exist {
                let d = dst.display();
                let msg =
                    format!("Target already exists: cp returned EEXIST ({d} already exists) {d}");
                return Err(
                    match rusty_js_runtime::intrinsics::make_error_instance(rt, "Error", &msg) {
                        Some(id) => {
                            rt.object_set(
                                id,
                                "code".into(),
                                Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                                    "ERR_FS_CP_EEXIST",
                                ))),
                            );
                            RuntimeError::Thrown(Value::Object(id))
                        }
                        None => RuntimeError::TypeError(msg),
                    },
                );
            }
            return Ok(());
        }
        if let Some(parent) = dst.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        std::fs::copy(src, dst).map_err(|e| RuntimeError::TypeError(format!("cpSync: {e}")))?;
        if preserve_timestamps {
            cp_preserve_times(src, dst, &md)?;
        }
        Ok(())
    }
}

fn cp_preserve_times(
    src: &std::path::Path,
    dst: &std::path::Path,
    source_metadata: &std::fs::Metadata,
) -> Result<(), RuntimeError> {
    let times = std::fs::FileTimes::new()
        .set_accessed(
            source_metadata
                .accessed()
                .map_err(|e| RuntimeError::TypeError(format!("cpSync: {e}")))?,
        )
        .set_modified(
            source_metadata
                .modified()
                .map_err(|e| RuntimeError::TypeError(format!("cpSync: {e}")))?,
        );
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(dst)
        .or_else(|_| std::fs::OpenOptions::new().read(true).open(dst))
        .map_err(|e| RuntimeError::TypeError(format!("cpSync: {e}")))?;
    file.set_times(times)
        .map_err(|e| RuntimeError::TypeError(format!("cpSync: {e}")))?;
    let _ = src;
    Ok(())
}

fn cp_recursive(
    src: &std::path::Path,
    dst: &std::path::Path,
    recursive: bool,
) -> std::io::Result<()> {
    let md = std::fs::metadata(src)?;
    if md.is_dir() {
        if !recursive {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "cp: source is a directory and recursive is not set",
            ));
        }
        std::fs::create_dir_all(dst)?;
        for entry in std::fs::read_dir(src)? {
            let entry = entry?;
            let from = entry.path();
            let to = dst.join(entry.file_name());
            cp_recursive(&from, &to, true)?;
        }
        Ok(())
    } else {
        if let Some(parent) = dst.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        std::fs::copy(src, dst).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty_js_runtime::Runtime;

    fn fresh() -> Runtime {
        let mut rt = Runtime::new();
        rt.install_intrinsics();
        install(&mut rt);
        install_poll_io(&mut rt);
        rt
    }

    #[test]
    fn watcher_registry_is_scoped_by_runtime_agent_id() {
        WATCHERS.with(|w| w.borrow_mut().clear());
        let mut rt_a = Runtime::new_with_agent_id(AgentId::from_raw(1201));
        let mut rt_b = Runtime::new_with_agent_id(AgentId::from_raw(1202));
        let watcher_obj_b = rt_b.alloc_object(rusty_js_runtime::value::Object::new_ordinary());
        let id_b = register_watcher(
            &mut rt_b,
            "__cruft_missing_watch_target_b".to_string(),
            Vec::new(),
            None,
            None,
            false,
            watcher_obj_b,
            1,
            false,
            false,
        );

        assert!(!has_watchers(&rt_a));
        assert!(has_watchers(&rt_b));
        unregister_watcher(&mut rt_a, id_b);
        assert!(has_watchers(&rt_b));
        unregister_watcher(&mut rt_b, id_b);
        assert!(!has_watchers(&rt_b));
        WATCHERS.with(|w| w.borrow_mut().clear());
    }

    fn tmpdir(label: &str) -> std::path::PathBuf {
        let pid = std::process::id();
        let p = std::env::temp_dir().join(format!("cruft-fs-unit-{}-{}", pid, label));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("mkdir tmp");
        p
    }

    fn compile(src: &str) -> rusty_js_bytecode::CompiledModule {
        rusty_js_bytecode::compile_module(src).expect("compile")
    }

    fn run_with(rt: &mut Runtime, src: &str) {
        let m = compile(src);
        rt.run_module(&m).expect("run");
        rt.run_to_completion().expect("loop");
    }

    fn recorded(rt: &Runtime) -> Option<Value> {

        let v = rt.global_get("__last_recorded");
        if matches!(v, Value::Undefined) {
            None
        } else {
            Some(v)
        }
    }

    #[test]
    fn write_then_read_sync_utf8() {
        let dir = tmpdir("rw-utf8");
        let path = dir.join("a.txt");
        let mut rt = fresh();
        rt.define_global_property(
            "PATH",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                path.to_string_lossy().into_owned(),
            ))),
        );
        run_with(
            &mut rt,
            r#"fs.writeFileSync(PATH, "hello, world");
               __record(fs.readFileSync(PATH, "utf-8"));"#,
        );
        match recorded(&rt) {
            Some(Value::String(s)) => assert_eq!(s.as_str(), "hello, world"),
            other => panic!("unexpected: {:?}", other),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_sync_bytes_default_returns_array() {
        let dir = tmpdir("bytes");
        let path = dir.join("b.bin");
        std::fs::write(&path, [0x68u8, 0x69]).unwrap();
        let mut rt = fresh();
        rt.define_global_property(
            "PATH",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                path.to_string_lossy().into_owned(),
            ))),
        );
        run_with(
            &mut rt,
            r#"let b = fs.readFileSync(PATH); __record(b.length + ":" + b[0] + "," + b[1]);"#,
        );
        match recorded(&rt) {
            Some(Value::String(s)) => assert_eq!(s.as_str(), "2:104,105"),
            other => panic!("{:?}", other),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exists_sync_true_and_false() {
        let dir = tmpdir("exists");
        let present = dir.join("p");
        std::fs::write(&present, "x").unwrap();
        let missing = dir.join("missing");
        let mut rt = fresh();
        rt.define_global_property(
            "P",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                present.to_string_lossy().into_owned(),
            ))),
        );
        rt.define_global_property(
            "M",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                missing.to_string_lossy().into_owned(),
            ))),
        );
        run_with(
            &mut rt,
            "__record(fs.existsSync(P) + ',' + fs.existsSync(M));",
        );
        match recorded(&rt) {
            Some(Value::String(s)) => assert_eq!(s.as_str(), "true,false"),
            other => panic!("{:?}", other),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stat_sync_reports_file_and_size() {
        let dir = tmpdir("stat");
        let path = dir.join("s.txt");
        std::fs::write(&path, "abcd").unwrap();
        let mut rt = fresh();
        rt.define_global_property(
            "PATH",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                path.to_string_lossy().into_owned(),
            ))),
        );
        run_with(&mut rt, "let s = fs.statSync(PATH); __record(s.size + ',' + s.isFile() + ',' + s.isDirectory());");
        match recorded(&rt) {
            Some(Value::String(s)) => assert_eq!(s.as_str(), "4,true,false"),
            other => panic!("{:?}", other),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn readdir_sync_lists_entries() {
        let dir = tmpdir("dir");
        std::fs::write(dir.join("a"), "").unwrap();
        std::fs::write(dir.join("b"), "").unwrap();
        let mut rt = fresh();
        rt.define_global_property(
            "D",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                dir.to_string_lossy().into_owned(),
            ))),
        );
        run_with(&mut rt, "let e = fs.readdirSync(D); __record(e.length);");
        assert!(matches!(recorded(&rt), Some(Value::Number(n)) if n == 2.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mkdir_sync_recursive() {
        let dir = tmpdir("mkdir");
        let nested = dir.join("a/b/c");
        let mut rt = fresh();
        rt.define_global_property(
            "D",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                nested.to_string_lossy().into_owned(),
            ))),
        );
        run_with(
            &mut rt,
            "fs.mkdirSync(D, {recursive: true}); __record(fs.existsSync(D));",
        );
        assert!(matches!(recorded(&rt), Some(Value::Boolean(true))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unlink_sync_removes() {
        let dir = tmpdir("unlink");
        let path = dir.join("u");
        std::fs::write(&path, "x").unwrap();
        let mut rt = fresh();
        rt.define_global_property(
            "P",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                path.to_string_lossy().into_owned(),
            ))),
        );
        run_with(&mut rt, "fs.unlinkSync(P); __record(fs.existsSync(P));");
        assert!(matches!(recorded(&rt), Some(Value::Boolean(false))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn writefile_sync_then_readfilesync_bytes_roundtrip() {
        let dir = tmpdir("byte-rt");
        let path = dir.join("r.bin");
        let mut rt = fresh();
        rt.define_global_property(
            "PATH",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                path.to_string_lossy().into_owned(),
            ))),
        );

        run_with(
            &mut rt,
            r#"let arr = [72, 73]; arr.length = 2;
               fs.writeFileSync(PATH, arr);
               __record(fs.readFileSync(PATH, "utf8"));"#,
        );
        match recorded(&rt) {
            Some(Value::String(s)) => assert_eq!(s.as_str(), "HI"),
            other => panic!("{:?}", other),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn async_read_resolves_through_poll_io() {
        let dir = tmpdir("async-read");
        let path = dir.join("a.txt");
        std::fs::write(&path, "async-payload").unwrap();
        let mut rt = fresh();
        rt.define_global_property(
            "PATH",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                path.to_string_lossy().into_owned(),
            ))),
        );

        run_with(
            &mut rt,
            r#"Promise.then(fs.readFile(PATH, "utf-8"), function(s) {
                  __record(s);
               });"#,
        );
        match recorded(&rt) {
            Some(Value::String(s)) => assert_eq!(s.as_str(), "async-payload"),
            other => panic!("{:?}", other),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn whole_file_readers_reject_sparse_files_past_node_limit_before_allocating() {
        let dir = tmpdir("readfile-limit");
        let path = dir.join("too-large.bin");
        std::fs::File::create(&path)
            .unwrap()
            .set_len(FS_READFILE_MAX_BYTES + 1)
            .unwrap();
        let mut rt = fresh();
        rt.define_global_property(
            "PATH",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                path.to_string_lossy().into_owned(),
            ))),
        );
        run_with(
            &mut rt,
            r#"let sync;
               try { fs.readFileSync(PATH); } catch (e) { sync = e.name + ":" + e.code; }
               fs.readFile(PATH, function(err) {
                 __record(sync + ":" + err.name + ":" + err.code);
               });"#,
        );
        assert!(matches!(
            recorded(&rt),
            Some(Value::String(ref s))
                if s.as_str() == "RangeError:ERR_FS_FILE_TOO_LARGE:RangeError:ERR_FS_FILE_TOO_LARGE"
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn async_exists_resolves_through_poll_io() {
        let dir = tmpdir("async-exists");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("p");
        std::fs::write(&path, "x").unwrap();
        let mut rt = fresh();
        rt.define_global_property(
            "P",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                path.to_string_lossy().into_owned(),
            ))),
        );
        run_with(
            &mut rt,
            r#"Promise.then(fs.exists(P), function(b) { __record(b ? "yes" : "no"); });"#,
        );
        assert!(matches!(recorded(&rt), Some(Value::String(ref s)) if s.as_str() == "yes"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn async_write_then_read_chain() {
        let dir = tmpdir("async-chain");
        let path = dir.join("c.txt");
        let mut rt = fresh();
        rt.define_global_property(
            "PATH",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                path.to_string_lossy().into_owned(),
            ))),
        );
        run_with(
            &mut rt,
            r#"Promise.then(fs.writeFile(PATH, "chained"), function() {
                  Promise.then(fs.readFile(PATH, "utf-8"), function(s) { __record(s); });
               });"#,
        );
        match recorded(&rt) {
            Some(Value::String(s)) => assert_eq!(s.as_str(), "chained"),
            other => panic!("{:?}", other),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn callback_readfile_invokes_err_first_callback() {
        let dir = tmpdir("callback-read");
        let path = dir.join("a.txt");
        std::fs::write(&path, "callback-payload").unwrap();
        let mut rt = fresh();
        rt.define_global_property(
            "PATH",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                path.to_string_lossy().into_owned(),
            ))),
        );
        run_with(
            &mut rt,
            r#"let ret = fs.readFile(PATH, "utf8", function(err, data) {
                  __record(typeof ret + ":" + (err === null) + ":" + data);
               });"#,
        );
        match recorded(&rt) {
            Some(Value::String(s)) => assert_eq!(s.as_str(), "undefined:true:callback-payload"),
            other => panic!("{:?}", other),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn callback_writefile_invokes_after_write() {
        let dir = tmpdir("callback-write");
        let path = dir.join("w.txt");
        let mut rt = fresh();
        rt.define_global_property(
            "PATH",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                path.to_string_lossy().into_owned(),
            ))),
        );
        run_with(
            &mut rt,
            r#"let ret = fs.writeFile(PATH, "callback-write", function(err) {
                  __record(typeof ret + ":" + (err === null) + ":" + fs.readFileSync(PATH, "utf8"));
               });"#,
        );
        match recorded(&rt) {
            Some(Value::String(s)) => assert_eq!(s.as_str(), "undefined:true:callback-write"),
            other => panic!("{:?}", other),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn callback_exists_invokes_with_boolean() {
        let dir = tmpdir("callback-exists");
        let path = dir.join("p");
        std::fs::write(&path, "x").unwrap();
        let mut rt = fresh();
        rt.define_global_property(
            "P",
            Value::String(Rc::new(rusty_js_runtime::value::JsString::from(
                path.to_string_lossy().into_owned(),
            ))),
        );
        run_with(
            &mut rt,
            r#"let ret = fs.exists(P, function(ok) {
                  __record(typeof ret + ":" + ok);
               });"#,
        );
        match recorded(&rt) {
            Some(Value::String(s)) => assert_eq!(s.as_str(), "undefined:true"),
            other => panic!("{:?}", other),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn io_err_code_preserves_emfile_raw_errno() {
        let error = std::io::Error::from_raw_os_error(24);
        assert_eq!(io_err_code(&error), "EMFILE");
        assert_eq!(node_errno("EMFILE"), Some(-24));
        assert_eq!(node_strerror("EMFILE"), Some("too many open files"));
    }

    #[test]
    fn io_err_code_preserves_exdev_raw_errno() {
        let error = std::io::Error::from_raw_os_error(18);
        assert_eq!(io_err_code(&error), "EXDEV");
        assert_eq!(node_errno("EXDEV"), Some(-18));
        assert_eq!(
            node_strerror("EXDEV"),
            Some("cross-device link not permitted")
        );
    }

    #[test]
    fn io_err_code_preserves_enospc_raw_errno() {
        let error = std::io::Error::from_raw_os_error(28);
        assert_eq!(io_err_code(&error), "ENOSPC");
        assert_eq!(node_errno("ENOSPC"), Some(-28));
        assert_eq!(node_strerror("ENOSPC"), Some("no space left on device"));
    }
}
