//! The tab tree: 1 bar per level, the leaf is the page. Each node keeps its own pick, so a tab
//! comes back as it was left.

use std::collections::HashMap;

pub struct Node {
    pub name: &'static str,
    pub kids: &'static [Node],
}

const fn leaf(name: &'static str) -> Node {
    Node { name, kids: &[] }
}

/// The 2 renders of a family: solid (the lab renderer, solid2.rs), outline (GEO B).
static RENDERS: [Node; 2] = [leaf("solid"), leaf("outline")];

/// avatars: every avatar the app has (codehead's src/domain/avatar), 1 sub tab per category.
/// experiments: everything else; new stuff goes there.
pub static TREE: Node = Node {
    name: "",
    kids: &[
        Node {
            name: "avatars",
            kids: &[
                Node { name: "regi", kids: &[leaf("catalog"), leaf("float")] },
                Node { name: "geo", kids: &RENDERS },
                Node { name: "bio", kids: &RENDERS },
                Node { name: "space", kids: &RENDERS },
            ],
        },
        Node { name: "experiments", kids: &[leaf("loaders"), leaf("monolith"), leaf("big"), leaf("tokens"), leaf("colors")] },
        // codehead's own screens on a mock world (stage.rs: 1 scene per leaf)
        Node {
            name: "app",
            kids: &[
                Node { name: "screens", kids: &[leaf("new"), leaf("threads"), leaf("merge"), leaf("agents"), leaf("settings"), leaf("thread"), leaf("crew")] },
                Node { name: "thread", kids: &[leaf("chat"), leaf("changes"), leaf("merge"), leaf("files"), leaf("tokens")] },
                Node { name: "settings", kids: &[leaf("paths"), leaf("new-threads"), leaf("thread-view"), leaf("side-jobs"), leaf("sandbox"), leaf("sandbox-paths"), leaf("keys"), leaf("colors"), leaf("harnesses"), leaf("mcp"), leaf("shortcuts"), leaf("flows"), leaf("trackers"), leaf("projects")] },
                Node { name: "menus", kids: &[leaf("quick"), leaf("task"), leaf("commands"), leaf("threads"), leaf("thread-quick"), leaf("thread-actions"), leaf("thread-commands"), leaf("diff")] },
                Node { name: "dropdowns", kids: &[leaf("agents"), leaf("repo"), leaf("branch"), leaf("thread-agents")] },
                Node { name: "modals", kids: &[leaf("agent"), leaf("thread"), leaf("access")] },
            ],
        },
    ],
};

#[derive(Default)]
pub struct Nav {
    /// Per node path ("avatars/regi"): the picked kid.
    picks: HashMap<String, usize>,
}

impl Nav {
    /// Per level: the node path, its kids, the picked kid.
    pub fn levels(&self) -> Vec<(String, &'static [Node], usize)> {
        let mut out = Vec::new();
        let (mut node, mut path) = (&TREE, String::new());
        while !node.kids.is_empty() {
            let pick = self.picks.get(&path).copied().unwrap_or(0).min(node.kids.len() - 1);
            out.push((path.clone(), node.kids, pick));
            let kid = &node.kids[pick];
            path = if path.is_empty() { kid.name.to_string() } else { format!("{path}/{}", kid.name) };
            node = kid;
        }
        out
    }

    /// The page in view: "avatars/regi/catalog".
    pub fn leaf(&self) -> String {
        let levels = self.levels();
        let Some((path, kids, pick)) = levels.last() else { return String::new() };
        if path.is_empty() { kids[*pick].name.to_string() } else { format!("{path}/{}", kids[*pick].name) }
    }

    /// Moves the pick of LEVEL by DELTA (wraps).
    pub fn step(&mut self, level: usize, delta: i32) {
        let levels = self.levels();
        let Some((path, kids, pick)) = levels.get(level) else { return };
        let n = kids.len() as i32;
        self.picks.insert(path.clone(), (*pick as i32 + delta).rem_euclid(n) as usize);
    }

    /// Opens PAGE ("avatars/regi/float"). False: no such page.
    pub fn open(&mut self, page: &str) -> bool {
        let (mut node, mut path) = (&TREE, String::new());
        for part in page.split('/') {
            let Some(i) = node.kids.iter().position(|kid| kid.name == part) else { return false };
            self.picks.insert(path.clone(), i);
            path = if path.is_empty() { part.to_string() } else { format!("{path}/{part}") };
            node = &node.kids[i];
        }
        node.kids.is_empty()
    }

    /// Every page, in tab order.
    pub fn pages() -> Vec<String> {
        fn walk(node: &Node, path: &str, out: &mut Vec<String>) {
            for kid in node.kids {
                let p = if path.is_empty() { kid.name.to_string() } else { format!("{path}/{}", kid.name) };
                if kid.kids.is_empty() {
                    out.push(p);
                } else {
                    walk(kid, &p, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(&TREE, "", &mut out);
        out
    }

    /// The next page (DELTA 1) or the one before (-1), in tab order.
    pub fn cycle(&mut self, delta: i32) {
        let pages = Self::pages();
        let at = pages.iter().position(|p| *p == self.leaf()).unwrap_or(0) as i32;
        let next = &pages[(at + delta).rem_euclid(pages.len() as i32) as usize];
        self.open(next);
    }
}
