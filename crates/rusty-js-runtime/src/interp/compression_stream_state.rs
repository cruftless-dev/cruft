use std::collections::HashMap;

use super::Runtime;
use crate::intrinsics::CompressionState;

#[derive(Default)]
pub(super) struct RuntimeCompressionStreamState {
    streams: HashMap<u64, CompressionState>,
    next_id: u64,
}

impl RuntimeCompressionStreamState {
    pub(super) fn insert(&mut self, state: CompressionState) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.streams.insert(id, state);
        id
    }

    pub(super) fn get_mut(&mut self, id: u64) -> Option<&mut CompressionState> {
        self.streams.get_mut(&id)
    }

    pub(super) fn remove(&mut self, id: u64) -> Option<CompressionState> {
        self.streams.remove(&id)
    }
}

impl Runtime {
    pub(crate) fn compression_stream_insert(&mut self, state: CompressionState) -> u64 {
        self.compression_stream_state.insert(state)
    }

    pub(crate) fn compression_stream_get_mut(&mut self, id: u64) -> Option<&mut CompressionState> {
        self.compression_stream_state.get_mut(id)
    }

    pub(crate) fn compression_stream_remove(&mut self, id: u64) -> Option<CompressionState> {
        self.compression_stream_state.remove(id)
    }
}
