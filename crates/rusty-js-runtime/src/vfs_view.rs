
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;
use std::path::{Component, Path, PathBuf};

pub const VFS_ROOT: &str = "/dev/null/vfs";

#[derive(Clone, Debug)]
pub enum Entry {
    File(std::rc::Rc<[u8]>),
    Dir,
    Symlink(String),
}

enum Mount {
    Memory(BTreeMap<String, Entry>),
    Host(PathBuf),
}

thread_local! {
    static MOUNTS: RefCell<BTreeMap<String, Mount>> = RefCell::new(BTreeMap::new());
}

pub fn publish_memory(mount_point: &str, entries: Vec<(String, Entry)>) {
    let tree: BTreeMap<String, Entry> = entries.into_iter().collect();
    MOUNTS.with(|m| {
        m.borrow_mut()
            .insert(mount_point.to_string(), Mount::Memory(tree))
    });
}

pub fn publish_host(mount_point: &str, root: PathBuf) {
    MOUNTS.with(|m| {
        m.borrow_mut()
            .insert(mount_point.to_string(), Mount::Host(root))
    });
}

pub fn withdraw(mount_point: &str) {
    MOUNTS.with(|m| m.borrow_mut().remove(mount_point));
}

pub fn mount_root_of(path: &str) -> Option<String> {
    if !path.starts_with(VFS_ROOT) {
        return None;
    }
    let norm = normalize(path);
    MOUNTS.with(|m| {
        m.borrow()
            .keys()
            .find(|mp| norm == **mp || norm.starts_with(&format!("{mp}/")))
            .cloned()
    })
}

fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for c in Path::new(path).components() {
        match c {
            Component::Normal(s) => parts.push(s.to_str().unwrap_or("")),
            Component::ParentDir => {
                parts.pop();
            }
            _ => {}
        }
    }
    format!("/{}", parts.join("/"))
}

enum Resolved {
    Virtual(Entry, String),
    Host(PathBuf),
    Missing,
}

fn resolve(path: &Path) -> Option<Resolved> {
    let s = path.to_str()?;
    if !s.starts_with(VFS_ROOT) {
        return None;
    }
    let norm = normalize(s);
    MOUNTS.with(|m| {
        let mounts = m.borrow();
        for (mp, mount) in mounts.iter() {
            if norm != *mp && !norm.starts_with(&format!("{mp}/")) {
                continue;
            }
            let inner = if norm.len() == mp.len() {
                "/".to_string()
            } else {
                norm[mp.len()..].to_string()
            };
            return Some(match mount {
                Mount::Host(root) => {
                    let rel = inner.trim_start_matches('/');
                    Resolved::Host(if rel.is_empty() {
                        root.clone()
                    } else {
                        root.join(rel)
                    })
                }
                Mount::Memory(tree) => resolve_in_tree(tree, mp, &inner, 0),
            });
        }

        Some(Resolved::Missing)
    })
}

fn resolve_in_tree(
    tree: &BTreeMap<String, Entry>,
    mp: &str,
    inner: &str,
    depth: usize,
) -> Resolved {
    if depth > 40 {
        return Resolved::Missing;
    }

    let parts: Vec<&str> = inner.split('/').filter(|p| !p.is_empty()).collect();
    let mut cur = String::new();
    for (i, part) in parts.iter().enumerate() {
        cur.push('/');
        cur.push_str(part);
        match tree.get(&cur) {
            None => return Resolved::Missing,
            Some(Entry::Symlink(target)) => {
                let base = if target.starts_with('/') {
                    target.clone()
                } else {
                    let parent = cur.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
                    format!("{parent}/{target}")
                };
                let rest = parts[i + 1..].join("/");
                let next = normalize(&if rest.is_empty() {
                    base
                } else {
                    format!("{base}/{rest}")
                });
                return resolve_in_tree(tree, mp, &next, depth + 1);
            }
            Some(_) => {}
        }
    }
    let key = if cur.is_empty() { "/".to_string() } else { cur };
    match tree.get(&key) {
        Some(e) => Resolved::Virtual(
            e.clone(),
            format!("{mp}{}", if key == "/" { "" } else { &key }),
        ),
        None if key == "/" => Resolved::Virtual(Entry::Dir, mp.to_string()),
        None => Resolved::Missing,
    }
}

fn not_found(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::NotFound,
        format!("ENOENT: no such file or directory '{}'", path.display()),
    )
}

pub fn is_file(path: &Path) -> bool {
    match resolve(path) {
        None => path.is_file(),
        Some(Resolved::Virtual(Entry::File(_), _)) => true,
        Some(Resolved::Host(h)) => h.is_file(),
        Some(_) => false,
    }
}

pub fn is_dir(path: &Path) -> bool {
    match resolve(path) {
        None => path.is_dir(),
        Some(Resolved::Virtual(Entry::Dir, _)) => true,
        Some(Resolved::Host(h)) => h.is_dir(),
        Some(_) => false,
    }
}

pub fn read<P: AsRef<Path>>(path: P) -> io::Result<Vec<u8>> {
    let path = path.as_ref();
    match resolve(path) {
        None => std::fs::read(path),
        Some(Resolved::Virtual(Entry::File(bytes), _)) => Ok(bytes.to_vec()),
        Some(Resolved::Virtual(Entry::Dir, _)) => Err(io::Error::new(
            io::ErrorKind::Other,
            "EISDIR: illegal operation on a directory",
        )),
        Some(Resolved::Host(h)) => std::fs::read(h),
        Some(_) => Err(not_found(path)),
    }
}

pub fn read_to_string<P: AsRef<Path>>(path: P) -> io::Result<String> {
    let path = path.as_ref();
    match resolve(path) {
        None => std::fs::read_to_string(path),
        Some(Resolved::Host(h)) => std::fs::read_to_string(h),
        Some(_) => {
            let bytes = read(path)?;
            String::from_utf8(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
        }
    }
}

pub fn canonicalize<P: AsRef<Path>>(path: P) -> io::Result<PathBuf> {
    let path = path.as_ref();
    match resolve(path) {
        None => std::fs::canonicalize(path),
        Some(Resolved::Virtual(_, external)) => Ok(PathBuf::from(external)),
        Some(Resolved::Host(h)) => {
            let real = std::fs::canonicalize(&h)?;
            let s = path.to_str().unwrap_or_default();
            let norm = normalize(s);
            MOUNTS.with(|m| {
                for (mp, mount) in m.borrow().iter() {
                    if let Mount::Host(root) = mount {
                        if norm == *mp || norm.starts_with(&format!("{mp}/")) {
                            let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.clone());
                            if let Ok(rel) = real.strip_prefix(&root) {
                                return Ok(Path::new(mp).join(rel));
                            }
                        }
                    }
                }
                Ok(real)
            })
        }
        Some(Resolved::Missing) => Err(not_found(path)),
    }
}

pub trait VfsPathExt {
    fn vfs_is_file(&self) -> bool;
    fn vfs_is_dir(&self) -> bool;
    fn vfs_canonicalize(&self) -> io::Result<PathBuf>;
}

impl VfsPathExt for Path {
    fn vfs_is_file(&self) -> bool {
        is_file(self)
    }
    fn vfs_is_dir(&self) -> bool {
        is_dir(self)
    }
    fn vfs_canonicalize(&self) -> io::Result<PathBuf> {
        canonicalize(self)
    }
}
