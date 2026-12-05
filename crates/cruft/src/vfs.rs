
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryProviderError {
    InvalidPath,
    NotFound,
    AlreadyExists,
    ParentNotFound,
    ParentIsFile,
    IsDirectory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VfsStateError {
    UnknownProvider,
    InvalidPath,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum MemoryEntry {
    Directory,
    File(Vec<u8>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryMetadata {
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub atime_ms: i64,
    pub mtime_ms: i64,
}

impl MemoryMetadata {
    fn directory() -> Self {
        Self {
            mode: 0o777,
            uid: 0,
            gid: 0,
            atime_ms: 0,
            mtime_ms: 0,
        }
    }

    fn file() -> Self {
        Self {
            mode: 0o666,
            ..Self::directory()
        }
    }
}

#[derive(Debug, Clone)]
pub struct MemoryProvider {
    entries: BTreeMap<String, MemoryEntry>,
    metadata: BTreeMap<String, MemoryMetadata>,
}

impl Default for MemoryProvider {
    fn default() -> Self {
        let mut entries = BTreeMap::new();
        entries.insert("/".into(), MemoryEntry::Directory);
        let mut metadata = BTreeMap::new();
        metadata.insert("/".into(), MemoryMetadata::directory());
        Self { entries, metadata }
    }
}

impl MemoryProvider {
    pub fn mkdir(&mut self, path: &str, recursive: bool) -> Result<(), MemoryProviderError> {
        let path = canonical_provider_path(path)?;
        if self.entries.contains_key(&path) {
            return Err(MemoryProviderError::AlreadyExists);
        }
        let parent = provider_parent(&path).expect("non-root paths have a parent");
        match self.entries.get(parent) {
            Some(MemoryEntry::Directory) => {}
            Some(MemoryEntry::File(_)) => return Err(MemoryProviderError::ParentIsFile),
            None if recursive => self.ensure_directories(parent)?,
            None => return Err(MemoryProviderError::ParentNotFound),
        }
        self.entries.insert(path.clone(), MemoryEntry::Directory);
        self.metadata.insert(path, MemoryMetadata::directory());
        Ok(())
    }

    pub fn write_file(&mut self, path: &str, bytes: Vec<u8>) -> Result<(), MemoryProviderError> {
        let path = canonical_provider_path(path)?;
        let parent = provider_parent(&path).expect("non-root paths have a parent");
        match self.entries.get(parent) {
            Some(MemoryEntry::Directory) => {}
            Some(MemoryEntry::File(_)) => return Err(MemoryProviderError::ParentIsFile),
            None => return Err(MemoryProviderError::ParentNotFound),
        }
        if matches!(self.entries.get(&path), Some(MemoryEntry::Directory)) {
            return Err(MemoryProviderError::IsDirectory);
        }
        self.entries.insert(path.clone(), MemoryEntry::File(bytes));
        self.metadata
            .entry(path)
            .or_insert_with(MemoryMetadata::file);
        Ok(())
    }

    pub fn read_file(&self, path: &str) -> Result<&[u8], MemoryProviderError> {
        let path = canonical_provider_path(path)?;
        match self.entries.get(&path) {
            Some(MemoryEntry::File(bytes)) => Ok(bytes),
            Some(MemoryEntry::Directory) => Err(MemoryProviderError::IsDirectory),
            None => Err(MemoryProviderError::NotFound),
        }
    }

    pub fn exists(&self, path: &str) -> Result<bool, MemoryProviderError> {
        Ok(self.entries.contains_key(&canonical_provider_path(path)?))
    }

    pub fn metadata(&self, path: &str) -> Result<MemoryMetadata, MemoryProviderError> {
        let path = canonical_provider_path(path)?;
        self.metadata
            .get(&path)
            .copied()
            .ok_or(MemoryProviderError::NotFound)
    }

    pub fn chmod(&mut self, path: &str, mode: u32) -> Result<(), MemoryProviderError> {
        let path = canonical_provider_path(path)?;
        let metadata = self
            .metadata
            .get_mut(&path)
            .ok_or(MemoryProviderError::NotFound)?;
        metadata.mode = mode;
        Ok(())
    }

    pub fn chown(&mut self, path: &str, uid: u32, gid: u32) -> Result<(), MemoryProviderError> {
        let path = canonical_provider_path(path)?;
        let metadata = self
            .metadata
            .get_mut(&path)
            .ok_or(MemoryProviderError::NotFound)?;
        metadata.uid = uid;
        metadata.gid = gid;
        Ok(())
    }

    pub fn utimes(
        &mut self,
        path: &str,
        atime_ms: i64,
        mtime_ms: i64,
    ) -> Result<(), MemoryProviderError> {
        let path = canonical_provider_path(path)?;
        let metadata = self
            .metadata
            .get_mut(&path)
            .ok_or(MemoryProviderError::NotFound)?;
        metadata.atime_ms = atime_ms;
        metadata.mtime_ms = mtime_ms;
        Ok(())
    }

    pub fn copy_file(
        &mut self,
        source: &str,
        destination: &str,
    ) -> Result<(), MemoryProviderError> {
        let bytes = self.read_file(source)?.to_vec();
        self.write_file(destination, bytes)
    }

    fn ensure_directories(&mut self, path: &str) -> Result<(), MemoryProviderError> {
        if path == "/" {
            return Ok(());
        }
        let parent = provider_parent(path).expect("non-root paths have a parent");
        match self.entries.get(parent) {
            Some(MemoryEntry::Directory) => {}
            Some(MemoryEntry::File(_)) => return Err(MemoryProviderError::ParentIsFile),
            None => self.ensure_directories(parent)?,
        }
        self.entries
            .entry(path.to_owned())
            .or_insert(MemoryEntry::Directory);
        self.metadata
            .entry(path.to_owned())
            .or_insert_with(MemoryMetadata::directory);
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MountOwner {
    pub provider: u64,
    pub relative: usize,
}

#[derive(Debug, Default)]
pub struct MountRegistry {
    mounts: BTreeMap<String, u64>,
}

#[derive(Debug, Default)]
pub struct ProviderDescriptors {
    next: u64,
    entries: BTreeMap<u64, String>,
}

#[derive(Debug, Default)]
pub struct VfsState {
    next_provider: u64,
    providers: BTreeMap<u64, MemoryProvider>,
    mounts: MountRegistry,
    mounted_roots: BTreeMap<u64, String>,
}

impl VfsState {
    pub fn create_memory_provider(&mut self) -> u64 {
        self.next_provider = self.next_provider.saturating_add(1);
        let provider = self.next_provider;
        self.providers.insert(provider, MemoryProvider::default());
        provider
    }

    pub fn provider(&self, provider: u64) -> Option<&MemoryProvider> {
        self.providers.get(&provider)
    }

    pub fn provider_mut(&mut self, provider: u64) -> Option<&mut MemoryProvider> {
        self.providers.get_mut(&provider)
    }

    pub fn mount(&mut self, provider: u64) -> Result<String, VfsStateError> {
        if !self.providers.contains_key(&provider) {
            return Err(VfsStateError::UnknownProvider);
        }
        if let Some(root) = self.mounted_roots.get(&provider) {
            return Ok(root.clone());
        }
        let root = format!("/dev/null/vfs/{provider}");
        debug_assert!(self.mounts.mount(root.clone(), provider));
        self.mounted_roots.insert(provider, root.clone());
        Ok(root)
    }

    pub fn unmount(&mut self, provider: u64) -> Result<(), VfsStateError> {
        if !self.providers.contains_key(&provider) {
            return Err(VfsStateError::UnknownProvider);
        }
        if let Some(root) = self.mounted_roots.remove(&provider) {
            debug_assert!(self.mounts.unmount(&root, provider));
        }
        Ok(())
    }

    pub fn provider_path(&self, path: &str) -> Result<Option<(u64, String)>, VfsStateError> {
        let Some(owner) = self.mounts.owner(path) else {
            return Ok(None);
        };
        let relative = &path[owner.relative..];
        let relative = if relative.is_empty() { "/" } else { relative };
        let relative = canonical_provider_path(relative).map_err(|_| VfsStateError::InvalidPath)?;
        Ok(Some((owner.provider, relative)))
    }
}

impl ProviderDescriptors {
    pub fn open(&mut self, path: String) -> u64 {
        self.next = self.next.saturating_add(1);
        let descriptor = self.next;
        self.entries.insert(descriptor, path);
        descriptor
    }

    pub fn path(&self, descriptor: u64) -> Option<&str> {
        self.entries.get(&descriptor).map(String::as_str)
    }

    pub fn close(&mut self, descriptor: u64) -> Option<String> {
        self.entries.remove(&descriptor)
    }
}

impl MountRegistry {
    pub fn mount(&mut self, root: String, provider: u64) -> bool {
        let root = canonical_mount_root(&root);
        if self.mounts.contains_key(&root) {
            return false;
        }
        self.mounts.insert(root, provider);
        true
    }

    pub fn unmount(&mut self, root: &str, provider: u64) -> bool {
        let root = canonical_mount_root(root);
        if self.mounts.get(&root).copied() != Some(provider) {
            return false;
        }
        self.mounts.remove(&root);
        true
    }

    pub fn owner(&self, path: &str) -> Option<MountOwner> {
        let path = canonical_mount_root(path);
        self.mounts
            .iter()
            .filter_map(|(root, provider)| {
                let remainder = path.strip_prefix(root)?;
                if !remainder.is_empty() && !remainder.starts_with('/') {
                    return None;
                }
                Some(MountOwner {
                    provider: *provider,
                    relative: root.len(),
                })
            })
            .max_by_key(|owner| owner.relative)
    }
}

fn canonical_mount_root(path: &str) -> String {
    let mut out = path.trim_end_matches('/').to_string();
    if out.is_empty() {
        out.push('/');
    }
    out
}

fn canonical_provider_path(path: &str) -> Result<String, MemoryProviderError> {
    if !path.starts_with('/') {
        return Err(MemoryProviderError::InvalidPath);
    }
    let mut parts = Vec::new();
    for component in path.split('/') {
        match component {
            "" | "." => {}
            ".." => return Err(MemoryProviderError::InvalidPath),
            component => parts.push(component),
        }
    }
    Ok(if parts.is_empty() {
        "/".into()
    } else {
        format!("/{}", parts.join("/"))
    })
}

fn provider_parent(path: &str) -> Option<&str> {
    if path == "/" {
        return None;
    }
    let slash = path.rfind('/').expect("absolute path contains slash");
    Some(if slash == 0 { "/" } else { &path[..slash] })
}

const VFS_FACADE_JS: &str = include_str!("vfs_facade.js");

static EXPERIMENTAL_VFS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn admit_experimental_vfs() {
    EXPERIMENTAL_VFS.store(true, std::sync::atomic::Ordering::Relaxed);
}

static VFS_LOAD: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub fn set_vfs_load(source: &str) {
    let _ = VFS_LOAD.set(source.to_string());
}

pub fn vfs_load_source() -> Option<&'static str> {
    VFS_LOAD.get().map(String::as_str)
}

pub fn js_string_literal(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn refuse_experimental_vfs() {
    EXPERIMENTAL_VFS.store(false, std::sync::atomic::Ordering::Relaxed);
}

pub fn experimental_vfs_enabled() -> bool {
    EXPERIMENTAL_VFS.load(std::sync::atomic::Ordering::Relaxed)
}

pub const HOST_BINDINGS: &[(&str, &str)] = &[
    ("fs", "__cruft_vfs_host_fs"),
    ("fs_promises", "__cruft_vfs_host_fs_promises"),
    ("path", "__cruft_vfs_host_path"),
    ("buffer", "__cruft_vfs_host_buffer"),
    ("events", "__cruft_vfs_host_events"),
    ("url", "__cruft_vfs_host_url"),
];

fn js_str(v: Option<&rusty_js_runtime::value::Value>) -> String {
    match v {
        Some(rusty_js_runtime::value::Value::String(s)) => s.as_str().to_string(),
        _ => String::new(),
    }
}

fn install_view_publisher(rt: &mut rusty_js_runtime::Runtime) {
    use rusty_js_runtime::value::Value;
    use rusty_js_runtime::vfs_view::{self, Entry};
    let obj = crate::register::new_object(rt);
    crate::register::register_method(rt, obj, "memory", |rt, args| {
        let mp = js_str(args.first());
        let mut entries = Vec::new();
        if let Some(Value::Object(arr)) = args.get(1) {
            let len = match rt.object_get(*arr, "length") {
                Value::Number(n) => n as usize,
                _ => 0,
            };
            let mut i = 0;
            while i + 2 < len {
                let path = js_str(Some(&rt.object_get(*arr, &i.to_string())));
                let kind = js_str(Some(&rt.object_get(*arr, &(i + 1).to_string())));
                let payload = js_str(Some(&rt.object_get(*arr, &(i + 2).to_string())));
                let entry = match kind.as_str() {
                    "d" => Entry::Dir,
                    "l" => Entry::Symlink(payload),
                    _ => Entry::File(
                        payload
                            .chars()
                            .map(|c| c as u32 as u8)
                            .collect::<Vec<u8>>()
                            .into(),
                    ),
                };
                entries.push((path, entry));
                i += 3;
            }
        }
        vfs_view::publish_memory(&mp, entries);
        Ok(Value::Undefined)
    });
    crate::register::register_method(rt, obj, "host", |_rt, args| {
        vfs_view::publish_host(
            &js_str(args.first()),
            std::path::PathBuf::from(js_str(args.get(1))),
        );
        Ok(Value::Undefined)
    });
    crate::register::register_method(rt, obj, "withdraw", |_rt, args| {
        vfs_view::withdraw(&js_str(args.first()));
        Ok(Value::Undefined)
    });

    crate::register::register_method(rt, obj, "hostModule", |rt, args| {
        let spec = js_str(args.first());
        match rt.resolve_builtin_namespace(&spec) {
            Ok(ns) => Ok(match rt.object_get(ns, "default") {
                Value::Object(d) => Value::Object(d),
                _ => Value::Object(ns),
            }),
            Err(_) => Ok(Value::Undefined),
        }
    });
    rt.define_global_property("__cruft_vfs_view", Value::Object(obj));
}

pub fn install(rt: &mut rusty_js_runtime::Runtime) {
    install_view_publisher(rt);
    if let Err(e) = rt.run_script(VFS_FACADE_JS, "cruft:internal/vfs_facade.js") {
        eprintln!("[cruft] node:vfs install failed: {e:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_longest_complete_prefix_and_releases_on_unmount() {
        let mut mounts = MountRegistry::default();
        assert!(mounts.mount("/dev/null/vfs/1".into(), 1));
        assert!(mounts.mount("/dev/null/vfs/1/nested".into(), 2));
        assert_eq!(
            mounts.owner("/dev/null/vfs/1/nested/a"),
            Some(MountOwner {
                provider: 2,
                relative: 22
            })
        );
        assert_eq!(mounts.owner("/dev/null/vfs/1x/a"), None);
        assert!(mounts.unmount("/dev/null/vfs/1", 1));
        assert_eq!(mounts.owner("/dev/null/vfs/1/a"), None);
    }

    #[test]
    fn provider_descriptors_are_closed_in_their_own_namespace() {
        let mut descriptors = ProviderDescriptors::default();
        let first = descriptors.open("/entry".into());
        assert_eq!(descriptors.path(first), Some("/entry"));
        assert_eq!(descriptors.close(first).as_deref(), Some("/entry"));
        assert_eq!(descriptors.path(first), None);
    }

    #[test]
    fn memory_provider_preserves_rooted_file_existence_and_missing_paths() {
        let mut provider = MemoryProvider::default();
        provider.mkdir("/src", false).unwrap();
        provider
            .write_file("/src/hello.txt", b"hello".to_vec())
            .unwrap();

        assert_eq!(provider.read_file("/src/hello.txt").unwrap(), b"hello");
        assert_eq!(provider.exists("/src/hello.txt"), Ok(true));
        assert_eq!(provider.exists("/missing"), Ok(false));
        assert_eq!(
            provider.read_file("/missing"),
            Err(MemoryProviderError::NotFound)
        );
    }

    #[test]
    fn memory_provider_never_escapes_its_root_or_synthesizes_parents() {
        let mut provider = MemoryProvider::default();
        assert_eq!(
            provider.write_file("/missing/child", vec![]),
            Err(MemoryProviderError::ParentNotFound)
        );
        assert_eq!(
            provider.mkdir("relative", false),
            Err(MemoryProviderError::InvalidPath)
        );
        assert_eq!(
            provider.mkdir("/src/../outside", true),
            Err(MemoryProviderError::InvalidPath)
        );
    }

    #[test]
    fn memory_provider_keeps_metadata_and_copies_inside_its_namespace() {
        let mut provider = MemoryProvider::default();
        provider.mkdir("/src", true).unwrap();
        provider
            .write_file("/src/hello.txt", b"hello world".to_vec())
            .unwrap();
        provider.chmod("/src/hello.txt", 0o644).unwrap();
        provider.chown("/src/hello.txt", 501, 20).unwrap();
        provider.utimes("/src/hello.txt", 12, 34).unwrap();
        provider
            .copy_file("/src/hello.txt", "/src/copy.txt")
            .unwrap();

        assert_eq!(provider.read_file("/src/copy.txt").unwrap(), b"hello world");
        assert_eq!(
            provider.metadata("/src/hello.txt").unwrap(),
            MemoryMetadata {
                mode: 0o644,
                uid: 501,
                gid: 20,
                atime_ms: 12,
                mtime_ms: 34
            }
        );
        assert_eq!(
            provider.chmod("/missing", 0o644),
            Err(MemoryProviderError::NotFound)
        );
    }

    #[test]
    fn state_mounts_route_relative_paths_and_unmount_revokes_only_the_route() {
        let mut state = VfsState::default();
        let provider = state.create_memory_provider();
        state
            .provider_mut(provider)
            .unwrap()
            .mkdir("/src", true)
            .unwrap();
        let root = state.mount(provider).unwrap();

        assert_eq!(root, "/dev/null/vfs/1");
        assert_eq!(state.mount(provider).unwrap(), root);
        assert_eq!(
            state.provider_path("/dev/null/vfs/1/src/hello.txt"),
            Ok(Some((provider, "/src/hello.txt".into())))
        );
        assert_eq!(state.provider_path("/dev/null/vfs/1x/src"), Ok(None));
        state.unmount(provider).unwrap();
        state.unmount(provider).unwrap();
        assert_eq!(
            state.provider_path("/dev/null/vfs/1/src/hello.txt"),
            Ok(None)
        );
        assert!(state.provider(provider).is_some());
    }
}
