use std::collections::HashSet;

thread_local! {
    static PENDING_NODE_WARNINGS: std::cell::RefCell<Vec<String>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static SEEN_NODE_WARNING_KEYS: std::cell::RefCell<HashSet<String>> =
        std::cell::RefCell::new(HashSet::new());
}

pub fn queue_node_warning(warning: String) {
    PENDING_NODE_WARNINGS.with(|warnings| warnings.borrow_mut().push(warning));
}

pub fn queue_node_warning_once(key: &str, warning: String) {
    SEEN_NODE_WARNING_KEYS.with(|seen| {
        let mut seen = seen.borrow_mut();
        if seen.insert(key.to_string()) {
            queue_node_warning(warning);
        }
    });
}

pub fn drain_pending_node_warnings() -> Vec<String> {
    PENDING_NODE_WARNINGS.with(|warnings| warnings.borrow_mut().drain(..).collect())
}
