use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::sync::{Arc, Mutex, OnceLock};

use super::Runtime;

struct NodeFsFdEntry {
    file: Arc<Mutex<File>>,
    owner_agent: Option<u64>,
    tracked_unmanaged: bool,
}

struct ProcessNodeFsFdTable {
    files: HashMap<i32, NodeFsFdEntry>,
    free_fds: BTreeSet<i32>,
    tracked_claims: HashMap<i32, u64>,
    next_fd: i32,
}

impl Default for ProcessNodeFsFdTable {
    fn default() -> Self {
        Self {
            files: HashMap::new(),
            free_fds: BTreeSet::new(),
            tracked_claims: HashMap::new(),
            next_fd: 3,
        }
    }
}

static PROCESS_FD_TABLE: OnceLock<Mutex<ProcessNodeFsFdTable>> = OnceLock::new();

fn process_fd_table() -> &'static Mutex<ProcessNodeFsFdTable> {
    PROCESS_FD_TABLE.get_or_init(|| Mutex::new(ProcessNodeFsFdTable::default()))
}

pub(super) struct RuntimeNodeFsFdTable;

impl Default for RuntimeNodeFsFdTable {
    fn default() -> Self {
        Self
    }
}

impl RuntimeNodeFsFdTable {
    fn insert(&mut self, file: File, owner: Option<(u64, bool)>) -> (i32, bool) {
        let mut table = process_fd_table().lock().expect("process fd table");
        let fd = if let Some(fd) = table.free_fds.iter().next().copied() {
            table.free_fds.remove(&fd);
            fd
        } else {
            let fd = table.next_fd;
            table.next_fd += 1;
            fd
        };
        let (owner_agent, tracked_unmanaged) = owner
            .map(|(agent, tracked)| (Some(agent), tracked))
            .unwrap_or((None, false));
        let duplicate = tracked_unmanaged
            && owner_agent.is_some_and(|agent| table.tracked_claims.get(&fd) == Some(&agent));
        if tracked_unmanaged {
            table
                .tracked_claims
                .insert(fd, owner_agent.expect("tracked owner"));
        }
        table.files.insert(
            fd,
            NodeFsFdEntry {
                file: Arc::new(Mutex::new(file)),
                owner_agent,
                tracked_unmanaged,
            },
        );
        (fd, duplicate)
    }

    fn get(&self, fd: i32) -> Option<Arc<Mutex<File>>> {
        process_fd_table()
            .lock()
            .expect("process fd table")
            .files
            .get(&fd)
            .map(|entry| entry.file.clone())
    }

    fn contains(&self, fd: i32) -> bool {
        process_fd_table()
            .lock()
            .expect("process fd table")
            .files
            .contains_key(&fd)
    }

    fn close_warns(&self, fd: i32, agent_id: u64, tracking_enabled: bool) -> bool {
        tracking_enabled
            && process_fd_table()
                .lock()
                .expect("process fd table")
                .files
                .get(&fd)
                .is_some_and(|entry| entry.owner_agent != Some(agent_id))
    }

    fn remove(&mut self, fd: i32, agent_id: u64) -> Option<Arc<Mutex<File>>> {
        let mut table = process_fd_table().lock().expect("process fd table");
        let entry = table.files.remove(&fd)?;
        table.free_fds.insert(fd);
        if entry.tracked_unmanaged && entry.owner_agent == Some(agent_id) {
            table.tracked_claims.remove(&fd);
        }
        Some(entry.file)
    }

    fn close_tracked_owned_by(&mut self, agent_id: u64) {
        let mut table = process_fd_table().lock().expect("process fd table");
        let closing: Vec<i32> = table
            .files
            .iter()
            .filter_map(|(fd, entry)| {
                (entry.owner_agent == Some(agent_id) && entry.tracked_unmanaged).then_some(*fd)
            })
            .collect();
        for fd in closing {
            table.files.remove(&fd);
            table.free_fds.insert(fd);
            table.tracked_claims.remove(&fd);
        }
    }
}

impl Runtime {
    pub fn node_fs_fd_set_unmanaged_tracking(&mut self, enabled: bool) {
        self.node_fs_fd_unmanaged_tracking = Some(enabled);
    }

    pub fn node_fs_fd_insert(&mut self, file: File) -> (i32, bool) {
        let owner = self
            .node_fs_fd_unmanaged_tracking
            .map(|enabled| (self.agent_id_raw(), enabled));
        self.node_fs_fd_table.insert(file, owner)
    }

    pub fn node_fs_fd_get(&self, fd: i32) -> Option<Arc<Mutex<File>>> {
        self.node_fs_fd_table.get(fd)
    }

    pub fn node_fs_fd_contains(&self, fd: i32) -> bool {
        self.node_fs_fd_table.contains(fd)
    }

    pub fn node_fs_fd_close_warns(&self, fd: i32) -> bool {
        self.node_fs_fd_table.close_warns(
            fd,
            self.agent_id_raw(),
            self.node_fs_fd_unmanaged_tracking == Some(true),
        )
    }

    pub fn node_fs_fd_remove(&mut self, fd: i32) -> Option<Arc<Mutex<File>>> {
        self.node_fs_fd_table.remove(fd, self.agent_id_raw())
    }

    pub fn node_fs_fd_close_tracked_owned(&mut self) {
        self.node_fs_fd_table
            .close_tracked_owned_by(self.agent_id_raw());
    }

    pub fn node_fs_fd_get_mut(&mut self, fd: i32) -> Option<Arc<Mutex<File>>> {
        self.node_fs_fd_table.get(fd)
    }
}
