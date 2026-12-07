
use std::cell::{Cell, RefCell};
use std::path::{Component, Path, PathBuf};

#[derive(Default)]
struct PermissionPolicy {
    read: Vec<PathBuf>,
    write: Vec<PathBuf>,
    child: bool,
    worker: bool,
    addons: bool,
    net: bool,
    inspector: bool,
    wasi: bool,
}

thread_local! {
    static POLICY: RefCell<Option<PermissionPolicy>> = const { RefCell::new(None) };

    static PRELOAD_PERMISSION_MODE: Cell<Option<bool>> = const { Cell::new(None) };
    static PRELOAD_SOURCE: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

pub fn set_preload_permission_mode(mode: Option<bool>) {
    PRELOAD_PERMISSION_MODE.with(|slot| slot.set(mode));
}

pub fn set_preload_source(source: Option<&Path>) {
    PRELOAD_SOURCE.with(|slot| {
        *slot.borrow_mut() = source.map(normalize);
    });
}

fn normalize(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| {
        let joined = if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(path))
                .unwrap_or_else(|_| path.to_path_buf())
        };

        let mut normalized = PathBuf::new();
        for component in joined.components() {
            match component {
                Component::CurDir => {}
                Component::ParentDir => {
                    normalized.pop();
                }
                Component::RootDir | Component::Prefix(_) | Component::Normal(_) => {
                    normalized.push(component.as_os_str());
                }
            }
        }
        normalized
    })
}

fn normalize_grant(grant: PathBuf) -> PathBuf {
    if grant == Path::new("*") {
        grant
    } else {
        normalize(&grant)
    }
}

fn startup_grants(name: &str) -> Vec<PathBuf> {
    std::env::var(name)
        .ok()
        .into_iter()
        .flat_map(|grants| grants.split(':').map(str::to_owned).collect::<Vec<_>>())
        .filter(|grant| !grant.is_empty())
        .map(PathBuf::from)
        .collect()
}

fn with_policy<R>(f: impl FnOnce(&mut PermissionPolicy) -> R) -> R {
    POLICY.with(|slot| {
        let mut slot = slot.borrow_mut();
        let policy = slot.get_or_insert_with(|| PermissionPolicy {

            read: startup_grants("CRUFT_NODE_ALLOW_FS_READ")
                .into_iter()
                .map(normalize_grant)
                .collect(),
            write: startup_grants("CRUFT_NODE_ALLOW_FS_WRITE")
                .into_iter()
                .map(normalize_grant)
                .collect(),
            child: std::env::var_os("CRUFT_NODE_ALLOW_CHILD_PROCESS").is_some(),
            worker: std::env::var_os("CRUFT_NODE_ALLOW_WORKER").is_some(),
            addons: std::env::var_os("CRUFT_NODE_ALLOW_ADDONS").is_some(),
            net: std::env::var_os("CRUFT_NODE_ALLOW_NET").is_some(),
            inspector: std::env::var_os("CRUFT_NODE_ALLOW_INSPECTOR").is_some(),
            wasi: std::env::var_os("CRUFT_NODE_ALLOW_WASI").is_some(),
        });
        f(policy)
    })
}

pub fn enabled() -> bool {
    PRELOAD_PERMISSION_MODE.with(|slot| {

        slot.get().unwrap_or(false) || std::env::var_os("CRUFT_NODE_PERMISSION_MODE").is_some()
    })
}

fn permits(grants: &[PathBuf], reference: Option<&Path>) -> bool {
    if grants.is_empty() {
        return false;
    }
    match reference {

        None => grants.iter().any(|grant| grant == Path::new("*")),
        Some(reference) => {
            let reference = normalize(reference);
            grants.iter().any(|grant| {
                if grant == Path::new("*") || reference.starts_with(grant) {
                    return true;
                }

                grant
                    .to_string_lossy()
                    .strip_suffix('*')
                    .is_some_and(|prefix| reference.to_string_lossy().starts_with(prefix))
            })
        }
    }
}

pub fn has(scope: &str, reference: Option<&Path>) -> bool {
    if !enabled() {
        return false;
    }
    with_policy(|policy| match scope {
        "fs.read" => permits(&policy.read, reference),
        "fs.write" => permits(&policy.write, reference),
        "child" => policy.child,
        "worker" => policy.worker,
        "addon" => policy.addons,
        "net" => policy.net,
        "inspector" => policy.inspector,
        "wasi" => policy.wasi,
        _ => false,
    })
}

pub fn allows_fs(read: bool, path: &Path) -> bool {

    if read
        && PRELOAD_SOURCE.with(|slot| {
            slot.borrow()
                .as_ref()
                .is_some_and(|source| *source == normalize(path))
        })
    {
        return true;
    }
    has(if read { "fs.read" } else { "fs.write" }, Some(path))
}

fn drop_grant(grants: &mut Vec<PathBuf>, reference: Option<&Path>) {
    match reference {
        None => grants.clear(),
        Some(reference) => {
            if grants.iter().any(|grant| grant == Path::new("*")) {
                return;
            }
            let reference = normalize(reference);
            grants.retain(|grant| normalize(grant) != reference);
        }
    }
}

pub fn drop(scope: &str, reference: Option<&Path>) {
    if !enabled() {
        return;
    }
    with_policy(|policy| match scope {
        "fs.read" => drop_grant(&mut policy.read, reference),
        "fs.write" => drop_grant(&mut policy.write, reference),
        "fs" => {
            drop_grant(&mut policy.read, reference);
            drop_grant(&mut policy.write, reference);
        }
        "child" if reference.is_none() => policy.child = false,
        "worker" if reference.is_none() => policy.worker = false,
        "net" if reference.is_none() => policy.net = false,
        "addon" if reference.is_none() => policy.addons = false,
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::permits;
    use std::path::PathBuf;

    #[test]
    fn trailing_wildcard_grant_matches_normalized_prefix_only() {
        let grants = vec![PathBuf::from("/workspace/test/parallel*")];
        assert!(permits(
            &grants,
            Some(PathBuf::from("/workspace/test/parallel/a.js").as_path())
        ));
        assert!(permits(
            &grants,
            Some(PathBuf::from("/workspace/test/parallel-extra.js").as_path())
        ));
        assert!(!permits(
            &grants,
            Some(PathBuf::from("/workspace/test/common/a.js").as_path())
        ));
    }
}
