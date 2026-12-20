//! Folders, smart folders, tags, tag groups, watch folders, item links, and custom fields.

use super::*;

impl Library {
    /// Tags of non-deleted items with their usage counts, sorted by name.
    pub fn tag_counts(&self) -> Vec<(String, usize)> {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for item in self.items.values().filter(|i| !i.deleted) {
            for t in &item.tags {
                *counts.entry(t.as_str()).or_default() += 1;
            }
        }
        let mut v: Vec<(String, usize)> = counts.into_iter().map(|(t, n)| (t.to_string(), n)).collect();
        v.sort_by_key(|a| a.0.to_lowercase());
        v
    }

    pub fn folder_counts(&self) -> HashMap<String, usize> {
        let mut counts = HashMap::new();
        for item in self.items.values().filter(|i| !i.deleted) {
            for f in &item.folders {
                *counts.entry(f.clone()).or_default() += 1;
            }
        }
        counts
    }

    pub fn folder_name(&self, id: &str) -> Option<&str> {
        self.meta.folders.iter().find(|f| f.id == id).map(|f| f.name.as_str())
    }

    pub fn child_folders(&self, parent: Option<&str>) -> Vec<&Folder> {
        let mut v: Vec<&Folder> = self
            .meta
            .folders
            .iter()
            .filter(|f| f.parent.as_deref() == parent)
            .collect();
        v.sort_by_key(|a| a.name.to_lowercase());
        v
    }

    /// Depth-first list of (id, name, depth), for menus.
    pub fn folder_flat(&self) -> Vec<(String, String, usize)> {
        fn walk(lib: &Library, parent: Option<&str>, depth: usize, out: &mut Vec<(String, String, usize)>) {
            for f in lib.child_folders(parent) {
                out.push((f.id.clone(), f.name.clone(), depth));
                walk(lib, Some(&f.id), depth + 1, out);
            }
        }
        let mut out = Vec::new();
        walk(self, None, 0, &mut out);
        out
    }

    pub fn add_folder(&mut self, name: &str, parent: Option<String>) -> String {
        let id = new_id();
        self.meta.folders.push(Folder {
            id: id.clone(),
            name: name.to_string(),
            parent,
            created_at: now_ms(),
            color: None,
            collapsed: false,
        });
        self.touch_meta();
        id
    }

    fn folder_mut(&mut self, id: &str) -> Option<&mut Folder> {
        self.meta.folders.iter_mut().find(|f| f.id == id)
    }

    pub fn set_folder_color(&mut self, id: &str, color: Option<[u8; 3]>) {
        if let Some(f) = self.folder_mut(id) {
            f.color = color;
            self.touch_meta();
        }
    }

    pub fn toggle_folder_collapsed(&mut self, id: &str) {
        if let Some(f) = self.folder_mut(id) {
            f.collapsed = !f.collapsed;
            self.touch_meta();
        }
    }

    /// Moves a folder under `parent` (None = top level). Refuses to create cycles.
    pub fn move_folder(&mut self, id: &str, parent: Option<String>) -> bool {
        if let Some(p) = &parent {
            if self.folder_with_descendants(id).contains(p) {
                return false;
            }
        }
        match self.folder_mut(id) {
            Some(f) => {
                f.parent = parent;
                self.touch_meta();
                true
            }
            None => false,
        }
    }

    pub fn add_smart_folder(&mut self, name: &str, filter: SavedFilter, parent: Option<String>, group: bool) -> String {
        let id = new_id();
        self.meta.smart_folders.push(SmartFolder {
            id: id.clone(),
            name: name.to_string(),
            filter,
            parent,
            group,
            collapsed: false,
        });
        self.touch_meta();
        id
    }

    /// Smart folders under `parent`, groups first, in creation order.
    pub fn child_smart_folders(&self, parent: Option<&str>) -> Vec<&SmartFolder> {
        let mut v: Vec<&SmartFolder> = self.meta.smart_folders.iter().filter(|s| s.parent.as_deref() == parent).collect();
        v.sort_by_key(|s| !s.group);
        v
    }

    fn smart_with_descendants(&self, id: &str) -> HashSet<String> {
        let mut out = HashSet::from([id.to_string()]);
        loop {
            let before = out.len();
            for s in &self.meta.smart_folders {
                if s.parent.as_ref().is_some_and(|p| out.contains(p)) {
                    out.insert(s.id.clone());
                }
            }
            if out.len() == before {
                return out;
            }
        }
    }

    pub fn toggle_smart_collapsed(&mut self, id: &str) {
        if let Some(s) = self.meta.smart_folders.iter_mut().find(|s| s.id == id) {
            s.collapsed = !s.collapsed;
            self.touch_meta();
        }
    }

    pub fn move_smart_folder(&mut self, id: &str, parent: Option<String>) -> bool {
        if parent.as_ref().is_some_and(|p| self.smart_with_descendants(id).contains(p)) {
            return false;
        }
        match self.meta.smart_folders.iter_mut().find(|s| s.id == id) {
            Some(s) => {
                s.parent = parent;
                self.touch_meta();
                true
            }
            None => false,
        }
    }

    pub fn update_smart_filter(&mut self, id: &str, filter: SavedFilter) {
        if let Some(s) = self.meta.smart_folders.iter_mut().find(|s| s.id == id) {
            s.filter = filter;
            self.touch_meta();
        }
    }

    /// Creates the built-in smart-folder tree (by rating, date, size, status,
    /// clips). Not by type: the sidebar's 類型 section already lists that.
    pub fn seed_default_smart_folders(&mut self) {
        use crate::model::{MediaKind, Orientation};
        let f = SavedFilter::default;
        let tree: Vec<(&str, Vec<(&str, SavedFilter)>)> = vec![
            (
                t!("依評分"),
                vec![
                    ("★★★★★", SavedFilter { min_rating: 5, ..f() }),
                    (t!("★4 以上"), SavedFilter { min_rating: 4, ..f() }),
                    (t!("未評分"), SavedFilter { unrated: true, ..f() }),
                ],
            ),
            (
                t!("依加入時間"),
                vec![
                    (t!("今天"), SavedFilter { added_days: Some(1), ..f() }),
                    (t!("最近 7 天"), SavedFilter { added_days: Some(7), ..f() }),
                    (t!("最近 30 天"), SavedFilter { added_days: Some(30), ..f() }),
                ],
            ),
            (
                t!("依尺寸"),
                vec![
                    (t!("橫向"), SavedFilter { orientation: Some(Orientation::Landscape), ..f() }),
                    (t!("直向"), SavedFilter { orientation: Some(Orientation::Portrait), ..f() }),
                    (t!("正方形"), SavedFilter { orientation: Some(Orientation::Square), ..f() }),
                    (t!("4K 以上"), SavedFilter { min_long_side: Some(3840), ..f() }),
                    (t!("大檔案（100 MB 以上）"), SavedFilter { min_size_mb: Some(100), ..f() }),
                ],
            ),
            (
                t!("整理狀態"),
                vec![
                    (t!("未分類"), SavedFilter { uncategorized: true, ..f() }),
                    (t!("未標籤"), SavedFilter { untagged: true, ..f() }),
                    (t!("保留在原位置"), SavedFilter { linked: Some(true), ..f() }),
                    (t!("找不到原始檔"), SavedFilter { missing: true, ..f() }),
                    (t!("從未使用"), SavedFilter { never_used: true, ..f() }),
                ],
            ),
            (
                t!("剪輯"),
                vec![
                    (
                        t!("待處理的直播"),
                        SavedFilter { kind: Some(MediaKind::Video), min_duration: Some(30.0 * 60.0), has_clips: Some(false), ..f() },
                    ),
                    (t!("有精華候選"), SavedFilter { has_candidates: true, ..f() }),
                    (t!("有片段"), SavedFilter { has_clips: Some(true), ..f() }),
                    (t!("沒有字幕的影音"), SavedFilter { has_subtitle: Some(false), ..f() }),
                ],
            ),
        ];
        // Again from the menu: only the groups not there (by name).
        let have: Vec<String> = self.meta.smart_folders.iter().filter(|s| s.group && s.parent.is_none()).map(|s| s.name.clone()).collect();
        for (group, children) in tree.into_iter().filter(|(g, _)| !have.iter().any(|h| h == g)) {
            let gid = self.add_smart_folder(group, f(), None, true);
            if let Some(g) = self.meta.smart_folders.iter_mut().find(|s| s.id == gid) {
                g.collapsed = true;
            }
            for (name, filter) in children {
                self.add_smart_folder(name, filter, Some(gid.clone()), false);
            }
        }
        self.meta.smart_defaults_seeded = true;
        self.touch_meta();
    }

    pub fn add_tag_group(&mut self, name: &str) -> String {
        let id = new_id();
        self.meta.tag_groups.push(crate::model::TagGroup { id: id.clone(), name: name.to_string(), tags: Vec::new(), collapsed: false });
        self.touch_meta();
        id
    }

    pub fn rename_tag_group(&mut self, id: &str, name: &str) {
        if let Some(g) = self.meta.tag_groups.iter_mut().find(|g| g.id == id) {
            g.name = name.to_string();
            self.touch_meta();
        }
    }

    pub fn delete_tag_group(&mut self, id: &str) {
        self.meta.tag_groups.retain(|g| g.id != id);
        self.touch_meta();
    }

    pub fn toggle_tag_group(&mut self, id: &str) {
        if let Some(g) = self.meta.tag_groups.iter_mut().find(|g| g.id == id) {
            g.collapsed = !g.collapsed;
            self.touch_meta();
        }
    }

    /// Puts `tag` in group `id` (None = ungrouped). A tag belongs to at most one group.
    pub fn set_tag_group(&mut self, tag: &str, id: Option<&str>) {
        for g in &mut self.meta.tag_groups {
            g.tags.retain(|t| t != tag);
            if Some(g.id.as_str()) == id {
                g.tags.push(tag.to_string());
                g.tags.sort_by_key(|t| t.to_lowercase());
            }
        }
        self.touch_meta();
    }

    pub fn rename_smart_folder(&mut self, id: &str, name: &str) {
        if let Some(s) = self.meta.smart_folders.iter_mut().find(|s| s.id == id) {
            s.name = name.to_string();
            self.touch_meta();
        }
    }

    pub fn delete_smart_folder(&mut self, id: &str) {
        let gone = self.smart_with_descendants(id);
        self.meta.smart_folders.retain(|s| !gone.contains(&s.id));
        self.touch_meta();
    }

    pub fn smart_folder(&self, id: &str) -> Option<&SmartFolder> {
        self.meta.smart_folders.iter().find(|s| s.id == id)
    }

    pub fn add_watch_folder(&mut self, path: PathBuf, link: bool) {
        if !self.meta.watch_folders.iter().any(|w| w.path == path) {
            self.meta.watch_folders.push(WatchFolder { path, link, folder: None, tags: Vec::new() });
            self.touch_meta();
        }
    }

    /// Relates two items both ways. False if either is missing or they are the same.
    pub fn link_items(&mut self, a: &str, b: &str) -> bool {
        if a == b || !self.items.contains_key(a) || !self.items.contains_key(b) {
            return false;
        }
        for (x, y) in [(a, b), (b, a)] {
            if let Some(it) = self.items.get_mut(x) {
                if !it.links.iter().any(|l| l == y) {
                    it.links.push(y.to_string());
                    self.touch(x);
                }
            }
        }
        true
    }

    /// Related items that are still there (not deleted for good or in the trash).
    pub fn linked(&self, id: &str) -> Vec<&Item> {
        self.items.get(id).map_or_else(Vec::new, |it| it.links.iter().filter_map(|l| self.items.get(l)).filter(|i| !i.deleted).collect())
    }

    /// Where a watch folder's new files go and which tags they get.
    pub fn set_watch_rule(&mut self, path: &Path, folder: Option<String>, tags: Vec<String>) {
        if let Some(w) = self.meta.watch_folders.iter_mut().find(|w| w.path == path) {
            if w.folder != folder || w.tags != tags {
                (w.folder, w.tags) = (folder, tags);
                self.touch_meta();
            }
        }
    }

    /// Every folder with its depth, in tree order (for pickers).
    pub fn folder_tree(&self) -> Vec<(usize, &Folder)> {
        fn walk<'a>(lib: &'a Library, parent: Option<&str>, depth: usize, out: &mut Vec<(usize, &'a Folder)>) {
            for f in lib.child_folders(parent) {
                out.push((depth, f));
                walk(lib, Some(&f.id), depth + 1, out);
            }
        }
        let mut out = Vec::new();
        walk(self, None, 0, &mut out);
        out
    }

    pub fn remove_watch_folder(&mut self, path: &Path) {
        self.meta.watch_folders.retain(|w| w.path != path);
        self.touch_meta();
    }

    pub fn rename_folder(&mut self, id: &str, name: &str) {
        if let Some(f) = self.meta.folders.iter_mut().find(|f| f.id == id) {
            f.name = name.to_string();
            self.touch_meta();
        }
    }

    fn folder_with_descendants(&self, id: &str) -> HashSet<String> {
        let mut out = HashSet::from([id.to_string()]);
        loop {
            let before = out.len();
            for f in &self.meta.folders {
                if f.parent.as_ref().is_some_and(|p| out.contains(p)) {
                    out.insert(f.id.clone());
                }
            }
            if out.len() == before {
                return out;
            }
        }
    }

    /// Deletes the folder and its subfolders. Items stay in the library.
    pub fn delete_folder(&mut self, id: &str) {
        let gone = self.folder_with_descendants(id);
        self.meta.folders.retain(|f| !gone.contains(&f.id));
        self.touch_meta();
        let affected: Vec<String> = self
            .items
            .values()
            .filter(|i| i.folders.iter().any(|f| gone.contains(f)))
            .map(|i| i.id.clone())
            .collect();
        self.capture(&affected);
        for iid in affected {
            if let Some(item) = self.items.get_mut(&iid) {
                item.folders.retain(|f| !gone.contains(f));
            }
            self.touch(&iid);
        }
    }

    pub fn rename_tag(&mut self, old: &str, new: &str) {
        for g in &mut self.meta.tag_groups {
            if let Some(t) = g.tags.iter_mut().find(|t| *t == old) {
                *t = new.to_string();
            }
            g.tags.sort_by_key(|t| t.to_lowercase());
            g.tags.dedup();
        }
        self.touch_meta();
        let affected: Vec<String> = self
            .items
            .values()
            .filter(|i| i.tags.iter().any(|t| t == old))
            .map(|i| i.id.clone())
            .collect();
        self.capture(&affected);
        for id in affected {
            if let Some(item) = self.items.get_mut(&id) {
                item.tags.retain(|t| t != old);
                if !item.tags.iter().any(|t| t == new) {
                    item.tags.push(new.to_string());
                }
            }
            self.touch(&id);
        }
    }

    pub fn delete_tag(&mut self, tag: &str) {
        for g in &mut self.meta.tag_groups {
            g.tags.retain(|t| t != tag);
        }
        self.touch_meta();
        let affected: Vec<String> = self
            .items
            .values()
            .filter(|i| i.tags.iter().any(|t| t == tag))
            .map(|i| i.id.clone())
            .collect();
        self.capture(&affected);
        for id in affected {
            if let Some(item) = self.items.get_mut(&id) {
                item.tags.retain(|t| t != tag);
            }
            self.touch(&id);
        }
    }

    /// Adds a custom field name (no-op if it exists). Returns false for an empty name.
    pub fn add_field(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        if !self.meta.fields.iter().any(|f| f == name) {
            self.meta.fields.push(name.to_string());
            self.touch_meta();
        }
        true
    }

    pub fn rename_field(&mut self, old: &str, new: &str) {
        let new = new.trim();
        if new.is_empty() || old == new {
            return;
        }
        self.meta.fields.retain(|f| f != new);
        if let Some(f) = self.meta.fields.iter_mut().find(|f| *f == old) {
            *f = new.to_string();
        }
        self.touch_meta();
        let affected: Vec<String> = self.items.values().filter(|i| i.fields.contains_key(old)).map(|i| i.id.clone()).collect();
        self.capture(&affected);
        for id in affected {
            if let Some(item) = self.items.get_mut(&id) {
                if let Some(v) = item.fields.remove(old) {
                    item.fields.insert(new.to_string(), v);
                }
            }
            self.touch(&id);
        }
    }

    pub fn delete_field(&mut self, name: &str) {
        self.meta.fields.retain(|f| f != name);
        self.touch_meta();
        let affected: Vec<String> = self.items.values().filter(|i| i.fields.contains_key(name)).map(|i| i.id.clone()).collect();
        self.capture(&affected);
        for id in affected {
            if let Some(item) = self.items.get_mut(&id) {
                item.fields.remove(name);
            }
            self.touch(&id);
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_item(id: &str) -> Item {
        serde_json::from_value(serde_json::json!({
            "id": id, "name": id, "file_name": format!("{id}.png"), "ext": "png",
            "kind": "image", "size": 10, "width": 100, "height": 100, "added_at": 0, "modified_at": 0
        }))
        .unwrap()
    }

    fn temp_lib(tag: &str) -> (PathBuf, Library) {
        let root = std::env::temp_dir().join(format!("orangelink-org-{tag}-{}", new_id()));
        let lib = Library::create(&root).unwrap();
        (root, lib)
    }

    #[test]
    fn move_folder_blocks_self_and_descendant_cycles() {
        let (root, mut lib) = temp_lib("move");
        let a = lib.add_folder("A", None);
        let b = lib.add_folder("B", Some(a.clone()));
        let c = lib.add_folder("C", Some(b.clone()));
        let d = lib.add_folder("D", None);
        assert!(!lib.move_folder(&a, Some(a.clone())), "cannot move into self");
        assert!(!lib.move_folder(&a, Some(b.clone())), "cannot move into child");
        assert!(!lib.move_folder(&a, Some(c.clone())), "cannot move into grandchild");
        assert!(lib.move_folder(&a, Some(d.clone())), "valid reparenting succeeds");
        assert_eq!(lib.meta.folders.iter().find(|f| f.id == a).unwrap().parent.as_deref(), Some(d.as_str()));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn delete_folder_clears_item_membership_and_removes_descendants() {
        let (root, mut lib) = temp_lib("del");
        let parent = lib.add_folder("Parent", None);
        let child = lib.add_folder("Child", Some(parent.clone()));
        let other = lib.add_folder("Other", None);
        let mut it = test_item("i1");
        it.folders = vec![parent.clone(), child.clone(), other.clone()];
        lib.insert_item(it);
        lib.delete_folder(&parent);
        assert!(lib.folder_name(&parent).is_none());
        assert!(lib.folder_name(&child).is_none());
        assert_eq!(lib.items["i1"].folders, vec![other]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rename_and_delete_tag_merges_duplicates_and_cleans_tag_groups() {
        let (root, mut lib) = temp_lib("tag");
        let g = lib.add_tag_group("Group");
        lib.set_tag_group("old", Some(&g));
        lib.set_tag_group("new", Some(&g));
        let mut it = test_item("i1");
        it.tags = vec!["old".into(), "new".into(), "keep".into()];
        lib.insert_item(it);
        lib.rename_tag("old", "new");
        assert_eq!(lib.items["i1"].tags, vec!["new", "keep"]);
        assert_eq!(lib.meta.tag_groups[0].tags, vec!["new"]);
        lib.delete_tag("new");
        assert_eq!(lib.items["i1"].tags, vec!["keep"]);
        assert!(lib.meta.tag_groups[0].tags.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn custom_fields_add_rename_and_delete_update_items() {
        let (root, mut lib) = temp_lib("field");
        assert!(!lib.add_field("   "));
        assert!(lib.add_field("Client"));
        assert!(lib.add_field("Client"));
        assert_eq!(lib.meta.fields.len(), 1);
        let mut it = test_item("i1");
        it.fields.insert("Client".into(), "Acme".into());
        lib.insert_item(it);
        lib.rename_field("Client", "Studio");
        assert_eq!(lib.meta.fields, vec!["Studio"]);
        assert_eq!(lib.items["i1"].fields.get("Studio").map(String::as_str), Some("Acme"));
        assert!(!lib.items["i1"].fields.contains_key("Client"));
        lib.delete_field("Studio");
        assert!(lib.meta.fields.is_empty());
        assert!(lib.items["i1"].fields.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn link_items_is_symmetric_and_ignores_self_or_duplicates() {
        let (root, mut lib) = temp_lib("link");
        lib.insert_item(test_item("a"));
        lib.insert_item(test_item("b"));
        assert!(!lib.link_items("a", "a"));
        assert!(!lib.link_items("a", "missing"));
        assert!(lib.link_items("a", "b"));
        assert!(lib.link_items("a", "b"), "idempotent for already-linked distinct items");
        assert_eq!(lib.linked("a").iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["b"]);
        assert_eq!(lib.linked("b").iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["a"]);
        let _ = fs::remove_dir_all(&root);
    }
}
