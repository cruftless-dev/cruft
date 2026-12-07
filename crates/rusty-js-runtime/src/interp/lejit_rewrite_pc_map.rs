
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RewritePcMap(Vec<(usize, usize)>);

pub(crate) struct RewriteCoordinateProof {
    bytecode: Vec<u8>,
    map: Option<RewritePcMap>,
}

impl RewriteCoordinateProof {
    pub(crate) fn snapshot(&self) -> Option<RewritePcMap> {
        self.map.clone()
    }
    pub(crate) fn new(bytecode: &[u8], boundaries: &[usize]) -> Self {
        Self {
            bytecode: bytecode.to_vec(),
            map: RewritePcMap::new(boundaries.iter().map(|&pc| (pc, pc)).collect()),
        }
    }

    pub(crate) fn observe(&mut self, bytecode: &[u8], rewrite: Option<&RewritePcMap>) {
        if bytecode == self.bytecode {
            return;
        }
        self.map = self.map.as_ref().and_then(|map| map.then(rewrite?));
        self.bytecode = bytecode.to_vec();
    }

    pub(crate) fn source_pc(&self, generated: usize, source_entry: usize) -> Option<usize> {
        self.map.as_ref()?.source_pc(generated, source_entry)
    }
}

impl RewritePcMap {
    pub(crate) fn new(pairs: Vec<(usize, usize)>) -> Option<Self> {
        if pairs.first() != Some(&(0, 0))
            || pairs
                .windows(2)
                .any(|w| w[0].0 >= w[1].0 || w[0].1 >= w[1].1)
        {
            return None;
        }
        Some(Self(pairs))
    }

    pub(crate) fn then(&self, next: &Self) -> Option<Self> {
        if self.0.last()?.1 != next.0.last()?.0 {
            return None;
        }
        Self::new(
            self.0
                .iter()
                .map(|&(source, intermediate)| {
                    let index = next
                        .0
                        .binary_search_by_key(&intermediate, |pair| pair.0)
                        .ok()?;
                    Some((source, next.0[index].1))
                })
                .collect::<Option<Vec<_>>>()?,
        )
    }

    pub(crate) fn source_pc(&self, generated: usize, source_entry: usize) -> Option<usize> {
        let index = self
            .0
            .binary_search_by_key(&generated, |pair| pair.1)
            .ok()?;
        source_entry.checked_add(self.0[index].0)
    }

    pub(crate) fn diagnostic_pairs(&self) -> &[(usize, usize)] {
        &self.0
    }
}
