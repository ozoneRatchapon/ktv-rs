use super::turns;
use super::types::{Booth, Placement, Requester, SungBy};
use crate::medley::MedleySlot;
use crate::types::{GuideTrack, QueueItem, Song};

impl Booth {
    /// Add a song; returns `true` when it became the current song (a new take starts).
    pub fn add(&mut self, song: Song, requester: Requester, placement: Placement) -> bool {
        self.add_by(song, requester, placement, &SungBy::default())
    }

    /// [`Booth::add`] for a named singer or a phone.
    pub fn add_by(&mut self, song: Song, requester: Requester, placement: Placement, by: &SungBy) -> bool {
        let item = self.new_item(song, requester, None, by);
        match (placement, self.current.is_some()) {
            (Placement::Next, true) => {
                let at = self.next_slot();
                self.queue.insert(at, item);
            }
            (Placement::Back, true) => self.queue.push(item),
            (Placement::Turn, true) => {
                let at = self.turn_slot(by);
                self.queue.insert(at, item);
            }
            (Placement::Now, _) | (_, false) => {
                self.current = Some(item);
                return true;
            }
        }
        false
    }

    /// Where "next" goes: after the rest of a medley that is being sung, so a request never splits it.
    fn next_slot(&self) -> usize {
        self.queue.iter().take_while(|it| it.is_medley_join()).count()
    }

    fn turn_slot(&self, by: &SungBy) -> usize {
        turns::slot(self.current.as_ref(), &self.queue, by.name.as_deref(), by.owner.as_deref())
    }

    fn new_item(&mut self, song: Song, requester: Requester, part: Option<MedleySlot>, by: &SungBy) -> QueueItem {
        let item = QueueItem {
            queue_id: self.next_queue_id,
            song,
            requester: requester.label().to_string(),
            part,
            singer: by.name.clone(),
            owner: by.owner.clone(),
        };
        self.next_queue_id += 1;
        item
    }

    /// Add a medley's parts as back-to-back entries, in order; `true` when its first part went on stage.
    pub fn add_medley(&mut self, parts: Vec<(Song, MedleySlot)>, requester: Requester, placement: Placement) -> bool {
        self.add_medley_by(parts, requester, placement, &SungBy::default())
    }

    /// [`Booth::add_medley`] for a named singer or a phone.
    pub fn add_medley_by(
        &mut self,
        parts: Vec<(Song, MedleySlot)>,
        requester: Requester,
        placement: Placement,
        by: &SungBy,
    ) -> bool {
        let mut items: Vec<QueueItem> =
            parts.into_iter().map(|(song, slot)| self.new_item(song, requester, Some(slot), by)).collect();
        if items.is_empty() {
            return false;
        }
        match (placement, self.current.is_some()) {
            (Placement::Next, true) => {
                let at = self.next_slot();
                self.queue.splice(at..at, items);
                false
            }
            (Placement::Back, true) => {
                self.queue.extend(items);
                false
            }
            (Placement::Turn, true) => {
                let at = self.turn_slot(by);
                self.queue.splice(at..at, items);
                false
            }
            (Placement::Now, _) | (_, false) => {
                let first = items.remove(0);
                self.queue.splice(0..0, items);
                self.current = Some(first);
                true
            }
        }
    }

    /// The song someone else may have to take the mic for: the next in the queue, unless it is the rest of the medley
    /// on stage, which follows straight on.
    pub fn handover(&self) -> Option<&QueueItem> {
        self.current.as_ref()?;
        self.queue.first().filter(|it| !it.is_medley_join())
    }

    /// Move the head of the queue on stage; `false` (and nothing playing) when the queue is empty.
    pub fn advance(&mut self) -> bool {
        match self.queue.is_empty() {
            true => {
                self.current = None;
                false
            }
            false => {
                self.current = Some(self.queue.remove(0));
                true
            }
        }
    }

    pub fn move_up(&mut self, index: usize) {
        if index > 0 && index < self.queue.len() {
            self.queue.swap(index, index - 1);
        }
    }

    pub fn move_down(&mut self, index: usize) {
        if index + 1 < self.queue.len() {
            self.queue.swap(index, index + 1);
        }
    }

    pub fn remove(&mut self, queue_id: u64) {
        self.queue.retain(|it| it.queue_id != queue_id);
    }

    /// Put the waiting songs in turn order.
    pub fn take_turns(&mut self) {
        self.queue = turns::sorted(self.current.as_ref(), std::mem::take(&mut self.queue));
    }

    /// Say who sings an entry (all its parts, for a medley); `None` clears the name.
    pub fn set_singer(&mut self, queue_id: u64, name: Option<&str>) {
        let entry = |it: &QueueItem| it.entry_id();
        let items = || self.current.iter().chain(&self.queue);
        let Some(id) = items().find(|it| it.queue_id == queue_id).map(entry) else { return };
        for item in self.current.iter_mut().chain(&mut self.queue).filter(|it| it.entry_id() == id) {
            item.singer = name.map(str::to_string);
        }
    }

    /// A waiting entry this phone asked for (by its first part), else `None`: on stage, gone or someone else's.
    fn owned(&self, queue_id: u64, owner: &str) -> Option<&QueueItem> {
        self.queue
            .iter()
            .find(|it| it.queue_id == queue_id && !it.is_medley_join() && it.owner.as_deref() == Some(owner))
    }

    /// Take back a phone's own waiting song (or whole medley); returns its title.
    pub fn remove_owned(&mut self, queue_id: u64, owner: &str) -> Option<String> {
        let item = self.owned(queue_id, owner)?;
        let (title, id) = (item.entry_title().to_string(), item.entry_id());
        self.queue.retain(|it| it.entry_id() != id);
        Some(title)
    }

    /// Another song in a phone's own waiting place. `false` when it is not theirs to change, or a medley.
    pub fn swap_owned(&mut self, queue_id: u64, owner: &str, song: Song) -> bool {
        let mine = self.owned(queue_id, owner).is_some_and(|it| it.part.is_none());
        match self.queue.iter_mut().find(|it| mine && it.queue_id == queue_id) {
            Some(item) => {
                item.song = song;
                true
            }
            None => false,
        }
    }

    pub fn clear_queue(&mut self) {
        self.queue.clear();
    }

    /// Put a guide on every copy of a song on stage or in the queue.
    pub fn set_guide(&mut self, song_id: &str, guide: Option<&GuideTrack>) {
        let items = self.current.iter_mut().chain(self.queue.iter_mut());
        for item in items.filter(|it| it.song.id == song_id) {
            item.song.guide = guide.cloned();
        }
    }
}
