//! Order storage: a vector of slots with a free list, so a slot index stays valid while its order rests.

use niscoa_types::md::L3Order;

/// Marks the absence of a neighbour in a level list.
pub(crate) const NIL: usize = usize::MAX;

/// One resting order and its neighbours in the queue of its level.
#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub(crate) order: L3Order,
    pub(crate) prev: usize,
    pub(crate) next: usize,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Slab {
    slots: Vec<Option<Node>>,
    free: Vec<usize>,
}

impl Slab {
    /// Stores `order` unlinked and returns its slot.
    pub(crate) fn insert(&mut self, order: L3Order) -> usize {
        let node = Node {
            order,
            prev: NIL,
            next: NIL,
        };
        if let Some(index) = self.free.pop()
            && let Some(slot) = self.slots.get_mut(index)
        {
            *slot = Some(node);
            return index;
        }
        // A vector never holds usize::MAX elements, so the new index is never NIL.
        self.slots.push(Some(node));
        self.slots.len().saturating_sub(1)
    }

    pub(crate) fn remove(&mut self, index: usize) -> Option<Node> {
        let node = self.slots.get_mut(index)?.take()?;
        self.free.push(index);
        Some(node)
    }

    pub(crate) fn get(&self, index: usize) -> Option<&Node> {
        self.slots.get(index)?.as_ref()
    }

    pub(crate) fn get_mut(&mut self, index: usize) -> Option<&mut Node> {
        self.slots.get_mut(index)?.as_mut()
    }
}

#[cfg(test)]
impl Slab {
    /// The slots and free-list entries allocated.
    pub(crate) fn capacity(&self) -> usize {
        self.slots.capacity().saturating_add(self.free.capacity())
    }
}
