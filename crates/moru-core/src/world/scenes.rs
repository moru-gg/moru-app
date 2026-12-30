//! What a player meets together, in the order it is met: signs beside each
//! other, a book, the lines a function or a row of command blocks prints one
//! after the other. And what the map says about them that they don't say
//! themselves, once for people and once for a model.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};

use super::blocks::{Cell, Runs, Side};
use super::flow::Beside;
use super::graph::{Edge, Graph, Node, Place, Way, line};
use super::place::{Cuboid, Step, Thing, brief};
use super::plan::{FoundIn, Plan, RowId, Settings, SiteRef, source_kind, spatial};
use super::resources::{Line, Resources};
use super::scan::Kind;
use super::scores::Sidebar;
use super::slots::Slots;
use super::text::{Class, Named};
use super::typed::Typing;
use super::visit::{Lane, Lined, Role, Site};
use crate::lines;
use crate::scene::{Area, BlockKind, CommandBlock, RowRef, Scene, SceneKind, Shown, Unknown};

/// Signs no farther apart than this, in blocks, are read together.
const NEAR: i32 = 4;
/// A scene that has more is cut in two.
const MAX_ROWS: usize = 40;
const MAX_CHARS: usize = 6_000;
/// A function that runs so many others with text is a list of them, not a
/// scene.
const MAX_KIDS: usize = 6;
/// Functions in functions.
const MAX_DEPTH: usize = 48;
/// Places told of one row, and conditions of one place.
const MAX_SHOWN: usize = 12;
const MAX_WHEN: usize = 6;
/// Of the line a row is a piece of.
const AROUND_CHARS: usize = 160;

/// A text in a group: where it is, and how many ticks after the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Met {
    pub at: SiteRef,
    pub ticks: u32,
}

/// Why texts are read together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Together {
    /// They hang or float near each other.
    Near,
    Commands,
    Functions,
    /// A book: its title and pages.
    Book,
    /// Items in one place: names and what stands below them.
    Items,
    Advancements,
    Dialog,
    /// Scoreboards, teams, boss bars, the map's own name.
    Level,
    Storage,
    /// A file of anything else.
    File,
}

pub(super) struct Group {
    pub together: Together,
    pub texts: Vec<Met>,
}

/// The text at a place of a document: one it has itself or, behind those, one
/// that shows lines of the map's language files.
fn site_in(part: &FoundIn, index: usize) -> &Site {
    match index.checked_sub(part.found.sites.len()) {
        None => &part.found.sites[index],
        Some(line) => &part.found.lines[line].site,
    }
}

fn site_of(found: &[FoundIn], (document, index): SiteRef) -> &Site {
    site_in(&found[document], index)
}

/// The keys of the lines of language files a text shows, by its pieces.
fn keys_of(found: &[FoundIn], (document, index): SiteRef) -> &[Vec<Option<String>>] {
    let part = &found[document].found;
    let line = index.checked_sub(part.sites.len());
    line.map_or(&[], |line| part.lines[line].keys.as_slice())
}

/// Whether someone reads it where it stands.
fn is_shown(site: &Site) -> bool {
    matches!(site.role, Role::Shown | Role::Loose)
}

/// Which texts are read together, before any of them is a row: the map's own,
/// and with `lines` those that show lines of its language files.
pub(super) fn groups(
    found: &[FoundIn],
    graph: &Graph<'_>,
    slots: &Slots<'_>,
    sidebar: &Sidebar,
    lines: bool,
) -> Vec<Group> {
    let mut sorted = Sorted::default();
    for (document, part) in found.iter().enumerate() {
        for (index, site) in part.found.sites.iter().enumerate() {
            let read = match site.role {
                Role::Shown | Role::Loose => true,
                Role::Kept => site
                    .slot
                    .as_ref()
                    .is_some_and(|slot| slots.shows(slot, &site.unit.plain())),
                Role::Letter => true,
                Role::Scored => sidebar.stands_at((document, index), site),
                Role::Follows => false,
            };
            if read {
                sorted.add(part, (document, index), site);
            }
        }
        let own = part.found.sites.len();
        let lined = part.found.lines.iter().enumerate().filter(|_| lines);
        for (index, Lined { site, .. }) in lined.filter(|(_, lined)| is_shown(&lined.site)) {
            sorted.add(part, (document, own + index), site);
        }
    }
    sorted.groups(found, graph)
}

impl Settings {
    pub fn of(groups: &[Group]) -> Self {
        let mut of = HashMap::new();
        for (index, group) in groups.iter().enumerate() {
            of.extend(group.texts.iter().map(|met| (met.at, index)));
        }
        Settings {
            members: groups
                .iter()
                .map(|group| group.texts.iter().map(|met| met.at).collect())
                .collect(),
            of,
        }
    }
}

/// Where one item lies: the document, its chunk, and which of its items.
type ItemAt = (usize, usize, usize);

/// Texts by what brings them together.
#[derive(Default)]
struct Sorted {
    /// Per dimension.
    near: BTreeMap<String, Vec<SiteRef>>,
    blocks: BTreeMap<(String, [i32; 3]), Vec<SiteRef>>,
    functions: BTreeMap<String, Vec<SiteRef>>,
    books: BTreeMap<(usize, usize, usize), Vec<SiteRef>>,
    /// The lore below names, by what has the items.
    lore: BTreeMap<(usize, usize, String), Vec<SiteRef>>,
    names: HashMap<ItemAt, SiteRef>,
    files: BTreeMap<(u8, String), (Option<Together>, Vec<SiteRef>)>,
}

/// The innermost item on the way.
pub(super) fn item(site: &Site) -> Option<&super::place::Item> {
    site.trail.iter().rev().find_map(|step| match step {
        Step::Item(item) => Some(item),
        _ => None,
    })
}

/// The block or entity a trail starts at.
pub(super) fn outermost(site: &Site) -> Option<&Thing> {
    match site.trail.first() {
        Some(Step::Thing(thing)) => Some(thing),
        _ => None,
    }
}

/// Whether a command in the world runs on its own, not by a click on words.
fn by_command(site: &Site) -> bool {
    matches!(site.trail.get(1), Some(Step::Order(_)))
}

/// A name that floats in the air is a line of text.
pub(super) fn floats(site: &Site) -> bool {
    let stand = |id: &str| {
        matches!(
            id,
            "armor_stand" | "ArmorStand" | "area_effect_cloud" | "AreaEffectCloud" | "interaction"
        )
    };
    matches!(site.unit.class, Class::Name(Named::Entity))
        && item(site).is_none()
        && site
            .trail
            .iter()
            .rev()
            .find_map(|step| match step {
                Step::Thing(thing) => Some(stand(&thing.id)),
                _ => None,
            })
            .unwrap_or(false)
}

impl Sorted {
    fn add(&mut self, part: &FoundIn, at: SiteRef, site: &Site) {
        let document = at.0;
        let region = matches!(part.source.kind, Kind::Region { .. });
        let own_item = item(site).map(|item| (document, site.id.chunk, item.number));
        let book = (document, site.id.chunk, site.book);
        match site.unit.class {
            Class::Page | Class::Quill => {
                return self.books.entry(book).or_default().push(at);
            }
            Class::Title if site.lane == Lane::Books => {
                return self.books.entry(book).or_default().insert(0, at);
            }
            _ if site.beside == Some(Beside::Author) => {
                let texts = self.books.entry(book).or_default();
                let title = |at: &SiteRef| site_in(part, at.1).unit.class == Class::Title;
                let below = usize::from(texts.first().is_some_and(title));
                return texts.insert(below, at);
            }
            Class::Lore => {
                let holder = match (region, outermost(site)) {
                    (true, Some(thing)) => format!("{:08}", thing.number),
                    _ => String::new(),
                };
                let holder = (document, site.id.chunk, holder);
                return self.lore.entry(holder).or_default().push(at);
            }
            Class::Name(_) if !floats(site) => {
                if let Some(item) = own_item {
                    self.names.entry(item).or_insert(at);
                }
                return;
            }
            _ => {}
        }
        // What a thing keeps in its data isn't read where it stands.
        if region && (by_command(site) || site.role != Role::Loose) {
            let Some(place) = site.at else { return };
            if by_command(site) {
                let block = (part.area.clone(), place);
                self.blocks.entry(block).or_default().push(at);
            } else {
                self.near.entry(part.area.clone()).or_default().push(at);
            }
            return;
        }
        let id = part.source.id.as_str();
        let folder = id.rsplit_once('/').map_or(id, |(folder, _)| folder);
        let (order, key, together) = match part.source.kind {
            Kind::Function => {
                return self.functions.entry(id.to_owned()).or_default().push(at);
            }
            Kind::Advancement => (0, format!("{}/{folder}", part.area), Together::Advancements),
            Kind::Dialog => (1, format!("{}/{id}", part.area), Together::Dialog),
            Kind::Described(field) => (2, format!("{}/{field}", part.area), Together::File),
            Kind::Level | Kind::Scoreboard | Kind::BossBars => (4, String::new(), Together::Level),
            Kind::Storage | Kind::Region { .. } => (5, part.source.path.clone(), Together::Storage),
            _ => (3, part.source.path.clone(), Together::File),
        };
        let file = self.files.entry((order, key)).or_default();
        file.0.get_or_insert(together);
        file.1.push(at);
    }

    fn groups(self, found: &[FoundIn], graph: &Graph<'_>) -> Vec<Group> {
        let site = |at: SiteRef| site_of(found, at);
        let all = |together: Together, texts: Vec<SiteRef>| Group {
            together,
            texts: texts.into_iter().map(|at| Met { at, ticks: 0 }).collect(),
        };
        let mut groups = Vec::new();
        for lore in self.lore.values() {
            // Each item's name, then what it says.
            let mut texts = Vec::with_capacity(2 * lore.len());
            for &at in lore {
                let named = item(site(at))
                    .and_then(|item| self.names.get(&(at.0, site(at).id.chunk, item.number)));
                texts.extend(named);
                texts.push(at);
            }
            groups.push(all(Together::Items, texts));
        }
        groups.extend(
            self.books
                .into_values()
                .map(|book| all(Together::Book, book)),
        );
        for (dimension, texts) in self.near {
            let faces: HashMap<[i32; 3], Side> = found
                .iter()
                .filter(|part| part.area == dimension)
                .flat_map(|part| &part.found.faces)
                .filter_map(|(at, face)| Some((*at, (*face)?)))
                .collect();
            let mut things: BTreeMap<[i32; 3], Vec<SiteRef>> = BTreeMap::new();
            for at in texts {
                if let Some(place) = site(at).at {
                    things.entry(place).or_default().push(at);
                }
            }
            for cluster in clusters(things.keys().copied().collect()) {
                let texts = walls(cluster, &faces)
                    .iter()
                    .flat_map(|at| things[at].iter().copied())
                    .collect();
                groups.push(all(Together::Near, texts));
            }
        }
        groups.extend(command_groups(self.blocks, graph));
        groups.extend(function_groups(self.functions, found, graph));
        groups.extend(
            self.files
                .into_values()
                .map(|(together, texts)| all(together.unwrap_or(Together::File), texts)),
        );
        groups
    }
}

/// Places in lumps in which each is near another, the lumps along the way a
/// player might walk.
fn clusters(places: Vec<[i32; 3]>) -> Vec<Vec<[i32; 3]>> {
    let mut cells: HashMap<[i32; 3], Vec<usize>> = HashMap::new();
    for (index, at) in places.iter().enumerate() {
        cells
            .entry(at.map(|at| at.div_euclid(NEAR)))
            .or_default()
            .push(index);
    }
    let mut lump: Vec<Option<usize>> = vec![None; places.len()];
    let mut lumps: Vec<Vec<[i32; 3]>> = Vec::new();
    for start in 0..places.len() {
        if lump[start].is_some() {
            continue;
        }
        let number = lumps.len();
        let mut own = Vec::new();
        let mut next = vec![start];
        lump[start] = Some(number);
        while let Some(index) = next.pop() {
            let at = places[index];
            own.push(at);
            let cell = at.map(|at| at.div_euclid(NEAR));
            for near in (Cuboid {
                from: cell.map(|at| at - 1),
                to: cell.map(|at| at + 1),
            })
            .blocks()
            {
                for &other in cells.get(&near).into_iter().flatten() {
                    let apart =
                        (0..3).any(|axis| places[other][axis].abs_diff(at[axis]) > NEAR as u32);
                    if lump[other].is_none() && !apart {
                        lump[other] = Some(number);
                        next.push(other);
                    }
                }
            }
        }
        own.sort_unstable();
        lumps.push(own);
    }
    lumps.sort_by_key(|lump| spatial(lump[0]));
    lumps
}

/// Signs as someone in front of them reads them: wall by wall, from the top
/// down and from left to right. What floats has its lines above each other.
fn walls(places: Vec<[i32; 3]>, faces: &HashMap<[i32; 3], Side>) -> Vec<[i32; 3]> {
    let mut walls: BTreeMap<(u8, i32, i32), Vec<[i32; 3]>> = BTreeMap::new();
    for at @ [x, _, z] in places {
        let wall = match faces.get(&at) {
            Some(Side::North) => (0, z, 0),
            Some(Side::South) => (1, z, 0),
            Some(Side::West) => (2, x, 0),
            Some(Side::East) => (3, x, 0),
            _ => (4, x, z),
        };
        walls.entry(wall).or_default().push(at);
    }
    for ((side, ..), signs) in &mut walls {
        signs.sort_by_key(|[x, y, z]| {
            let across = match side {
                0 => -x,
                1 => *x,
                2 => *z,
                3 => -z,
                _ => 0,
            };
            (Reverse(*y), across)
        });
    }
    let mut walls: Vec<Vec<[i32; 3]>> = walls.into_values().collect();
    walls.sort_by_key(|signs| spatial(signs[0]));
    walls.concat()
}

/// What command blocks print, in the order a signal or a chain gets to them.
fn command_groups(
    mut blocks: BTreeMap<(String, [i32; 3]), Vec<SiteRef>>,
    graph: &Graph<'_>,
) -> Vec<Group> {
    let places: BTreeMap<Place, (String, [i32; 3])> = blocks
        .keys()
        .filter_map(|key| {
            let dimension = graph.dimensions.iter().position(|name| *name == key.0)?;
            Some((
                Place {
                    dimension,
                    at: key.1,
                },
                key.clone(),
            ))
        })
        .collect();
    // First what nothing else in the world starts, then what goes round.
    let mut all: Vec<Place> = graph.commands.keys().copied().collect();
    all.sort_unstable();
    let in_world = |node: &Node| matches!(node, Node::Block(_) | Node::Set(..));
    let (starts, rest): (Vec<Node>, Vec<Node>) = graph
        .wired()
        .into_iter()
        .chain(all.into_iter().map(Node::Block))
        .partition(|node| !graph.starters(node).iter().any(|edge| in_world(&edge.from)));
    let mut taken: HashSet<Node> = HashSet::new();
    let mut groups: Vec<(Place, Group)> = Vec::new();
    for start in starts.into_iter().chain(rest) {
        let mut queue = BinaryHeap::from([Reverse((0, 0))]);
        let mut nodes = vec![start];
        let mut texts = Vec::new();
        let mut first = None;
        while let Some(Reverse((ticks, index))) = queue.pop() {
            let node = nodes[index].clone();
            if !taken.insert(node.clone()) {
                continue;
            }
            if let Node::Block(place) = &node
                && let Some(own) = places.get(place).and_then(|key| blocks.remove(key))
            {
                first.get_or_insert(*place);
                texts.extend(own.into_iter().map(|at| Met { at, ticks }));
            }
            for edge in graph.started(&node) {
                if matches!(edge.to, Node::Block(_)) && !taken.contains(&edge.to) {
                    nodes.push(edge.to.clone());
                    let after = ticks.saturating_add(edge.after.unwrap_or(0));
                    queue.push(Reverse((after, nodes.len() - 1)));
                }
            }
        }
        if let Some(first) = first {
            groups.push((
                first,
                Group {
                    together: Together::Commands,
                    texts,
                },
            ));
        }
    }
    // A command block whose block is gone from the world, or a minecart.
    groups.extend(blocks.into_iter().filter_map(|((name, at), own)| {
        let dimension = graph.dimensions.iter().position(|known| *known == name)?;
        let texts = own.into_iter().map(|at| Met { at, ticks: 0 }).collect();
        Some((
            Place { dimension, at },
            Group {
                together: Together::Commands,
                texts,
            },
        ))
    }));
    groups.sort_by_key(|(place, _)| (place.dimension, spatial(place.at)));
    groups.into_iter().map(|(_, group)| group).collect()
}

/// What functions print: each with the ones only it runs or schedules, in
/// the order that happens.
fn function_groups(
    texts: BTreeMap<String, Vec<SiteRef>>,
    found: &[FoundIn],
    graph: &Graph<'_>,
) -> Vec<Group> {
    // The one function that runs another, when there is just one.
    let mut functions: Vec<&str> = found
        .iter()
        .filter(|part| part.source.kind == Kind::Function)
        .map(|part| part.source.id.as_str())
        .collect();
    functions.sort_unstable();
    functions.dedup();
    let mut parent: HashMap<&str, String> = HashMap::new();
    let mut kids: HashMap<String, Vec<&str>> = HashMap::new();
    for &id in &functions {
        if let [
            Edge {
                from: Node::Function(from),
                ..
            },
        ] = graph.starters(&Node::Function(id.to_owned())).as_slice()
        {
            parent.insert(id, from.clone());
            kids.entry(from.clone()).or_default().push(id);
        }
    }
    // Which functions print something, themselves or by one below them.
    let mut speaks: HashSet<&str> = HashSet::new();
    for id in texts.keys() {
        let mut next = Some(id.as_str());
        while let Some(id) = next {
            next = match functions.binary_search(&id) {
                Ok(at) if speaks.insert(functions[at]) => parent.get(id).map(String::as_str),
                _ => None,
            };
        }
    }
    let mut hubs: HashSet<&str> = HashSet::new();
    for &id in &functions {
        let speaking = kids.get(id).into_iter().flatten();
        let speaking = speaking.filter(|kid| speaks.contains(*kid)).count();
        let ticks = graph
            .starters(&Node::Function(id.to_owned()))
            .iter()
            .any(|edge| edge.from == Node::Tag("#minecraft:tick".to_owned()));
        if speaking >= MAX_KIDS || (ticks && speaking > 1) {
            hubs.insert(id);
        }
    }
    let mut runs = Reading {
        texts: &texts,
        found,
        graph,
        parent: &parent,
        hubs: &hubs,
        taken: HashSet::new(),
    };
    let is_start = |id: &&&str| {
        parent
            .get(**id)
            .is_none_or(|from| hubs.contains(from.as_str()))
    };
    // Functions that only run each other have no start of their own.
    let starts = functions.iter().filter(is_start);
    let mut groups = Vec::new();
    for id in starts.chain(functions.iter()) {
        let mut texts = Vec::new();
        runs.follow(id, 0, 0, &mut texts);
        if !texts.is_empty() {
            texts.sort_by_key(|met| met.ticks);
            groups.push(Group {
                together: Together::Functions,
                texts,
            });
        }
    }
    groups
}

struct Reading<'a, 'f> {
    texts: &'a BTreeMap<String, Vec<SiteRef>>,
    found: &'a [FoundIn],
    graph: &'a Graph<'f>,
    parent: &'a HashMap<&'a str, String>,
    hubs: &'a HashSet<&'a str>,
    taken: HashSet<String>,
}

impl Reading<'_, '_> {
    /// The texts of a function, with those of the functions it runs where it
    /// runs them.
    fn follow(&mut self, id: &str, ticks: u32, depth: usize, met: &mut Vec<Met>) {
        enum Event<'e> {
            Text(SiteRef),
            Runs(&'e str, u32),
        }
        if depth > MAX_DEPTH || !self.taken.insert(id.to_owned()) {
            return;
        }
        let texts = self.texts.get(id).into_iter().flatten().map(|&at| {
            let site = site_of(self.found, at);
            (line(&site.trail).unwrap_or(0), Event::Text(at))
        });
        let mut events: Vec<(u32, Event<'_>)> = texts.collect();
        if !self.hubs.contains(id) {
            for edge in self.graph.started(&Node::Function(id.to_owned())) {
                if let Node::Function(to) = &edge.to
                    && self.parent.get(to.as_str()).is_some_and(|from| from == id)
                {
                    let after = ticks.saturating_add(edge.after.unwrap_or(0));
                    events.push((edge.line, Event::Runs(to, after)));
                }
            }
        }
        events.sort_by_key(|(line, _)| *line);
        for (_, event) in events {
            match event {
                Event::Text(at) => met.push(Met { at, ticks }),
                Event::Runs(to, ticks) => self.follow(to, ticks, depth + 1, met),
            }
        }
    }
}

// --- from groups to scenes ----------------------------------------------------

/// A row of a scene.
#[derive(Clone, Copy)]
pub(super) enum Row<'f> {
    /// One of the map's own.
    Own(RowId),
    /// A line of its language files.
    Line { key: &'f str, line: &'f Line },
}

impl Row<'_> {
    fn chars(self, plan: &Plan) -> usize {
        match self {
            Row::Own(row) => plan.source(row).2.chars().count(),
            Row::Line { line, .. } => line.text.chars().count(),
        }
    }

    fn refer(self, plan: &Plan) -> RowRef {
        let (file, key) = match self {
            Row::Own(row) => {
                let (file, key, _) = plan.source(row);
                (file, key)
            }
            Row::Line { key, line } => (&*line.path, key),
        };
        RowRef {
            file: file.to_owned(),
            key: key.to_owned(),
        }
    }
}

/// How the place of a text comes to be read, for people and for the model.
pub(super) struct Told<'g> {
    pub shown: Shown,
    /// The way it comes to run, and how many ways there are.
    pub way: Option<Way<'g>>,
    pub ways: usize,
}

pub(super) struct Teller<'a, 'f> {
    pub found: &'f [FoundIn],
    pub graph: &'a Graph<'f>,
    pub sidebar: &'a Sidebar,
    /// The node that runs each text's command.
    pub runners: HashMap<SiteRef, Node>,
    /// What each villager, chest or stand is called.
    pub called: HashMap<ItemAt, String>,
    /// What each item is called.
    pub items: HashMap<ItemAt, String>,
    /// Texts that commands type out, and those they let run.
    pub typed: HashSet<SiteRef>,
    pub running: HashSet<SiteRef>,
    /// Where the lines of the map's language files are shown.
    asked: HashMap<&'f str, Vec<SiteRef>>,
}

/// The scenes of a map: every row in exactly one, in reading order. A line of
/// its language files is where it is first shown, if `resources` have it.
pub(super) fn scenes<'f>(
    found: &'f [FoundIn],
    graph: &mut Graph<'f>,
    sidebar: &Sidebar,
    plan: &Plan,
    groups: &[Group],
    (typings, resources): (&[Typing], &'f Resources),
) -> Vec<Scene> {
    let mut rows: HashMap<SiteRef, Vec<RowId>> = HashMap::new();
    for (row, places) in plan.places.iter().enumerate() {
        for place in places {
            rows.entry(*place).or_default().push(row);
        }
    }
    let mut asked: HashMap<&str, Vec<SiteRef>> = HashMap::new();
    let mut names_of_lines: Vec<SiteRef> = Vec::new();
    for (document, part) in found.iter().enumerate() {
        let own = part.found.sites.len();
        for (index, Lined { site, keys }) in part.found.lines.iter().enumerate() {
            if !is_shown(site) {
                continue;
            }
            let at = (document, own + index);
            for key in keys.iter().flatten().flatten() {
                asked.entry(key).or_default().push(at);
            }
            names_of_lines.extend(matches!(site.unit.class, Class::Name(_)).then_some(at));
        }
    }
    let mut runners = HashMap::new();
    for &at in rows.keys().chain(asked.values().flatten()) {
        let trail = &site_of(found, at).trail;
        if let Some(node) = graph.runner(at.0, &found[at.0], trail) {
            runners.insert(at, node);
        }
    }
    let (running, typed): (Vec<_>, Vec<_>) = typings.iter().partition(|typing| typing.runs);
    let (running, typed) = (running.into_iter(), typed.into_iter());
    let mut told: HashSet<&str> = HashSet::new();
    // The lines a text shows that no text before it did.
    let mut lines_at = |at: SiteRef| -> Vec<Row<'f>> {
        let keys = keys_of(found, at).iter().flatten().flatten();
        let line = |key: &'f String| {
            let line = resources.line(key).filter(|_| told.insert(key))?;
            Some(Row::Line { key, line })
        };
        keys.filter_map(line).collect()
    };
    let teller = Teller {
        found,
        graph,
        sidebar,
        runners,
        called: HashMap::new(),
        items: HashMap::new(),
        typed: typed.map(|typing| typing.whole).collect(),
        running: running.map(|typing| typing.whole).collect(),
        asked,
    }
    .with_names();

    let mut taken = vec![false; plan.places.len()];
    let mut scenes = Vec::new();
    for group in groups {
        let mut own: Vec<(Row<'f>, Met)> = Vec::new();
        for met in &group.texts {
            for &row in rows.get(&met.at).into_iter().flatten() {
                // A speaker's name is a name, wherever it is said.
                let (path, ..) = plan.source(row);
                let class = teller.site(met.at).unit.class;
                let speaks =
                    path == super::plan::NAMES && !matches!(class, Class::Name(_) | Class::Holder);
                if !speaks && !std::mem::replace(&mut taken[row], true) {
                    own.push((Row::Own(row), *met));
                }
            }
            own.extend(lines_at(met.at).into_iter().map(|line| (line, *met)));
        }
        for part in parted(own, plan) {
            scenes.push(teller.scene(group, &part, plan));
        }
    }
    // Names nothing else says anything about, in the order of their list.
    let mut names: Vec<(Row<'f>, Met)> = Vec::new();
    for (row, places) in plan.places.iter().enumerate() {
        if !taken[row]
            && let Some(&at) = places.first()
        {
            names.push((Row::Own(row), Met { at, ticks: 0 }));
        }
    }
    for at in names_of_lines {
        let lines = lines_at(at).into_iter();
        names.extend(lines.map(|line| (line, Met { at, ticks: 0 })));
    }
    let names: Vec<Scene> = parted(names, plan)
        .iter()
        .map(|part| teller.names(part, plan))
        .collect();
    names.into_iter().chain(scenes).collect()
}

/// Rows in lots a model can take at once, cut where something else begins.
fn parted<'f>(rows: Vec<(Row<'f>, Met)>, plan: &Plan) -> Vec<Vec<(Row<'f>, Met)>> {
    let mut parts = Vec::new();
    let mut part: Vec<(Row<'f>, Met)> = Vec::new();
    let mut chars = 0;
    for (row, met) in rows {
        let own = row.chars(plan);
        if part.len() == MAX_ROWS || (!part.is_empty() && chars + own > MAX_CHARS) {
            // A pause, or another function, in the second half is a better
            // place to stop than the last line that fits.
            let half = part.len() / 2;
            let cut = (half + 1..part.len()).rev().find(|&at| {
                let (before, after) = (&part[at - 1].1, &part[at].1);
                before.ticks != after.ticks || before.at.0 != after.at.0
            });
            // The lines of a text stay together.
            let ends =
                |at: &usize| part[*at - 1].1.at != part.get(*at).map_or(met.at, |(_, met)| met.at);
            let cut = cut.or_else(|| (half + 1..=part.len()).rev().find(ends));
            let rest = part.split_off(cut.unwrap_or(part.len()));
            parts.push(std::mem::replace(&mut part, rest));
            chars = part.iter().map(|(row, _)| row.chars(plan)).sum();
        }
        chars += own;
        part.push((row, met));
    }
    if !part.is_empty() {
        parts.push(part);
    }
    parts
}

impl<'f> Teller<'_, 'f> {
    pub fn site(&self, at: SiteRef) -> &'f Site {
        site_of(self.found, at)
    }

    /// Everywhere a row is read.
    fn places<'p>(&'p self, row: Row<'_>, plan: &'p Plan) -> &'p [SiteRef] {
        match row {
            Row::Own(row) => &plan.places[row],
            Row::Line { key, .. } => self.asked.get(key).map_or(&[], Vec::as_slice),
        }
    }

    fn with_names(mut self) -> Self {
        for (document, part) in self.found.iter().enumerate() {
            let lined = part.found.lines.iter().map(|lined| &lined.site);
            for site in part.found.sites.iter().chain(lined) {
                if !matches!(site.unit.class, Class::Name(_)) {
                    continue;
                }
                let name = brief(&visible_name(site), 60);
                match site.trail.last() {
                    Some(Step::Item(item)) => {
                        let at = (document, site.id.chunk, item.number);
                        self.items.entry(at).or_insert(name);
                    }
                    Some(Step::Thing(thing)) => {
                        let at = (document, site.id.chunk, thing.number);
                        self.called.entry(at).or_insert(name);
                    }
                    _ => {}
                }
            }
        }
        self
    }

    /// Where a text is read, once for each way it comes to be.
    fn told(&self, at: SiteRef) -> Vec<Told<'_>> {
        let part = &self.found[at.0];
        let site = self.site(at);
        let region = matches!(part.source.kind, Kind::Region { .. });
        let own = super::place::order(&site.trail);
        let first_order = site
            .trail
            .iter()
            .position(|step| matches!(step, Step::Order(_)));
        // The thing that shows it, which for a command is the one it makes.
        let thing = site.trail[first_order.unwrap_or(0)..]
            .iter()
            .rev()
            .find_map(|step| match step {
                Step::Thing(thing) => Some(thing),
                _ => None,
            });
        let mut shown = Shown {
            holder: source_kind(site).to_owned(),
            at: thing.and_then(|thing| thing.at),
            back: site.key.contains("back") && matches!(site.unit.class, Class::Sign(_)),
            to: own.and_then(|order| order.to.clone()),
            when: own.map_or_else(Vec::new, |order| order.when.clone()),
            ..Shown::default()
        };
        let mut area = own.and_then(|order| order.area);
        if region {
            let made = thing.and_then(|thing| thing.dimension.clone());
            shown.dimension = made.or_else(|| {
                (first_order.is_none() || shown.at.is_some()).then(|| part.area.clone())
            });
        } else {
            shown.dimension = thing.and_then(|thing| thing.dimension.clone());
            shown.file = Some(part.source.path.clone());
            shown.line = line(&site.trail);
        }
        if first_order.is_some() && thing.is_some() && shown.at.is_none() {
            shown.unknown.push(Unknown::Place);
        }
        if region && by_command(site) {
            shown.block = self.command_block(site, &part.area);
        }
        let Some(node) = self.runners.get(&at) else {
            shown.unknown.extend(self.arguments(site, &shown.when));
            return vec![Told {
                shown,
                way: None,
                ways: 0,
            }];
        };
        let (ways, count) = self.graph.ways(node);
        let mut told = Vec::new();
        for way in ways {
            let mut one = shown.clone();
            let mut to = shown.to.clone();
            let mut after = Some(0u32);
            let mut awaited = own.and_then(|order| self.graph.awaited(order));
            for edge in &way.edges {
                one.via.push(self.graph.name(&edge.from));
                after = after
                    .zip(edge.after)
                    .map(|(all, more)| all.saturating_add(more));
                one.when.extend(edge.when.iter().cloned());
                area = area.or(edge.area);
                if let Some(order) = edge.order {
                    one.when.extend(order.when.iter().cloned());
                    area = area.or(order.area);
                    awaited = awaited.or_else(|| self.graph.awaited(order));
                    if to.as_deref() == Some("@s")
                        && let Some(runner) = &order.runner
                    {
                        to = Some(runner.clone());
                    }
                }
            }
            if let Some(trigger) = awaited {
                one.via.push(self.graph.name(&trigger));
                let clicks = self.graph.starters(&trigger);
                if let [click] = clicks.as_slice() {
                    one.via.push(self.graph.name(&click.from));
                }
            } else if way.lost {
                one.unknown.push(Unknown::Start);
            }
            one.when.truncate(MAX_WHEN);
            one.after = after.filter(|after| *after > 0);
            one.to = to;
            one.area = area.map(|Cuboid { from, to }| Area {
                dimension: match region {
                    true => Some(part.area.clone()),
                    false => None,
                },
                from,
                to,
            });
            if after.is_none() {
                one.unknown.push(Unknown::Argument);
            }
            one.unknown.extend(self.arguments(site, &one.when));
            one.unknown.sort_unstable();
            one.unknown.dedup();
            told.push(Told {
                shown: one,
                way: Some(way),
                ways: count,
            });
        }
        told
    }

    fn arguments(&self, site: &Site, when: &[String]) -> Option<Unknown> {
        let mut texts = site.unit.texts().chain(when.iter().map(String::as_str));
        texts
            .any(|text| text.contains("$("))
            .then_some(Unknown::Argument)
    }

    fn command_block(&self, site: &Site, area: &str) -> Option<CommandBlock> {
        let thing = outermost(site)?;
        let at = thing.at?;
        if !thing.block {
            return Some(CommandBlock {
                dimension: area.to_owned(),
                at,
                kind: Some(BlockKind::Minecart),
                redstone: false,
                conditional: false,
            });
        }
        let dimension = self
            .graph
            .dimensions
            .iter()
            .position(|name| *name == area)?;
        let command = self.graph.commands.get(&Place { dimension, at })?;
        let (kind, conditional) = match command.cell {
            Cell::Command {
                runs, conditional, ..
            } => (
                Some(match runs {
                    Runs::Once => BlockKind::Impulse,
                    Runs::Always => BlockKind::Repeating,
                    Runs::InChain => BlockKind::Chain,
                }),
                conditional,
            ),
            _ => (None, false),
        };
        Some(CommandBlock {
            dimension: area.to_owned(),
            at,
            kind,
            redstone: !command.always,
            conditional,
        })
    }

    fn scene(&self, group: &Group, part: &[(Row<'_>, Met)], plan: &Plan) -> Scene {
        let mut shown = Vec::new();
        let mut facts = Vec::with_capacity(part.len());
        for (index, (row, met)) in part.iter().enumerate() {
            let places = self.places(*row, plan);
            let others = places.iter().filter(|place| **place != met.at);
            let mut told = 0;
            for &at in std::iter::once(&met.at).chain(others) {
                for one in self.told(at) {
                    if at == met.at && facts.len() == index {
                        let mut own = self.facts(group.together, at, &one);
                        if let Row::Line { key, .. } = row {
                            own.stands(self.around(at, key));
                        }
                        facts.push(own);
                    }
                    if told < MAX_SHOWN {
                        told += 1;
                        shown.push(Shown {
                            row: index,
                            ..one.shown
                        });
                    }
                }
                if told >= MAX_SHOWN {
                    break;
                }
            }
        }
        let (about, notes) = self.about(group, part, &facts);
        Scene {
            id: id(part, plan),
            kind: self.kind(group.together, part),
            rows: refs(part, plan),
            about,
            notes,
            shown,
            texts: self.texts(part),
        }
    }

    /// The line on the screen that the line `key` of a language file is a
    /// piece of, with `…` for what the game fills in; `None` when it has
    /// nothing else in it.
    fn around(&self, at: SiteRef, key: &str) -> Option<String> {
        let own =
            |keys: &Vec<Option<String>>| keys.iter().position(|own| own.as_deref() == Some(key));
        let mut lines = keys_of(self.found, at).iter().enumerate();
        let (line, own) = lines.find_map(|(line, keys)| Some((line, own(keys)?)))?;
        let mut shown = String::new();
        let mut from = 0;
        let mut to = 0;
        for (index, part) in self.site(at).unit.lines[line].iter().enumerate() {
            let text = part.text().unwrap_or("…");
            if index == own {
                from = shown.len() + text.len() - text.trim_start_matches('\n').len();
                to = from.max(shown.len() + text.trim_end_matches('\n').len());
            }
            shown.push_str(text);
        }
        let start = shown[..from].rfind('\n').map_or(0, |at| at + 1);
        let end = shown[to..].find('\n').map_or(shown.len(), |at| to + at);
        let line = shown[start..end].trim();
        (line != shown[from..to].trim()).then(|| brief(line, AROUND_CHARS))
    }

    /// The rows that are the lines of one text, each a line of a language
    /// file by itself.
    fn texts(&self, part: &[(Row<'_>, Met)]) -> Vec<Vec<usize>> {
        let mut texts = Vec::new();
        let mut from = 0;
        for own in part.chunk_by(|one, next| one.1.at == next.1.at) {
            let at = own[0].1.at;
            let sign = matches!(self.site(at).unit.class, Class::Sign(_));
            let lines = alone(self.site(at), keys_of(self.found, at));
            // Each of the rows that has a line for itself, and which line.
            let rows = own
                .iter()
                .enumerate()
                .filter_map(|(index, (row, _))| match row {
                    Row::Line { key, line } => {
                        let place = lines.iter().position(|own| *own == Some(*key))?;
                        Some((from + index, place, line.text.as_str()))
                    }
                    Row::Own(_) => None,
                });
            let rows: Vec<(usize, usize, &str)> = rows.collect();
            for rows in rows.chunk_by(|one, next| one.0 + 1 == next.0 && one.1 + 1 == next.1) {
                let said: Vec<&str> = rows.iter().map(|row| row.2).collect();
                let found = match sign {
                    true => lines::whole(&said).into_iter().collect(),
                    false => lines::runs(&said),
                };
                let rows =
                    |lines: std::ops::Range<usize>| rows[lines].iter().map(|row| row.0).collect();
                texts.extend(found.into_iter().map(rows));
            }
            from += own.len();
        }
        texts
    }

    fn kind(&self, together: Together, part: &[(Row<'_>, Met)]) -> SceneKind {
        let said = || part.iter().any(|(_, met)| speaks(self.site(met.at)));
        match together {
            Together::Book => SceneKind::Book,
            Together::Items => SceneKind::Tooltip,
            Together::Advancements => SceneKind::Advancement,
            Together::Dialog | Together::Level => SceneKind::Interface,
            Together::Commands | Together::Functions if said() => SceneKind::Dialogue,
            _ => SceneKind::World,
        }
    }

    fn names(&self, part: &[(Row<'_>, Met)], plan: &Plan) -> Scene {
        let mut shown = Vec::new();
        for (index, (row, _)) in part.iter().enumerate() {
            let told = self.places(*row, plan).iter().flat_map(|at| self.told(*at));
            shown.extend(told.take(MAX_SHOWN).map(|one| Shown {
                row: index,
                ..one.shown
            }));
        }
        Scene {
            id: id(part, plan),
            kind: SceneKind::Names,
            rows: refs(part, plan),
            about: "Names of items, mobs and places on the map.".to_owned(),
            notes: part.iter().map(|(_, met)| self.owner(met.at)).collect(),
            shown,
            texts: Vec::new(),
        }
    }
}

/// The key of each line on the screen that is one line of a language file
/// and nothing else.
fn alone<'f>(site: &Site, keys: &'f [Vec<Option<String>>]) -> Vec<Option<&'f str>> {
    let mut lines = Vec::new();
    for (parts, keys) in site.unit.lines.iter().zip(keys) {
        // What is in the line so far: nothing, a key, or more than that.
        let mut line: Option<Option<&str>> = None;
        for (at, part) in parts.iter().enumerate() {
            let key = keys.get(at).and_then(Option::as_deref);
            let text = part.text().unwrap_or("…");
            for (index, text) in text.split('\n').enumerate() {
                if index > 0 {
                    lines.push(line.take().flatten());
                }
                if !text.trim().is_empty() {
                    let whole = !part.text().is_some_and(|text| text.contains('\n'));
                    line = Some(key.filter(|_| line.is_none() && whole));
                }
            }
        }
        lines.push(line.flatten());
    }
    lines
}

fn id(part: &[(Row<'_>, Met)], plan: &Plan) -> String {
    let RowRef { file, key } = part[0].0.refer(plan);
    format!("{file}#{key}")
}

fn refs(part: &[(Row<'_>, Met)], plan: &Plan) -> Vec<RowRef> {
    part.iter().map(|(row, _)| row.refer(plan)).collect()
}

pub(super) fn visible_name(site: &Site) -> String {
    let mut name = String::new();
    let shown = site.unit.shown();
    let mut chars = shown.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            name.push(c);
        }
    }
    name
}

/// What stands in front of a line like a name and is nobody who talks.
const LABELS: [&str; 24] = [
    "announcement",
    "attention",
    "credits",
    "danger",
    "debug",
    "error",
    "goal",
    "hint",
    "info",
    "level",
    "loading",
    "note",
    "objective",
    "progress",
    "quest",
    "reward",
    "score",
    "server",
    "stage",
    "task",
    "time",
    "tip",
    "tutorial",
    "warning",
];

/// Who says a text, as it tells itself: `<Guide> Hello`, `[Guide] Hello
/// there` or `Guide: Hello there, friend`.
pub(super) fn speaker(site: &Site) -> Option<String> {
    if !matches!(site.unit.class, Class::Text | Class::Chat) {
        return None;
    }
    let sentences = site.unit.sentences();
    let name = sentences.iter().find_map(|sentence| sentence.speaker());
    name.map(str::to_owned)
        .or_else(|| said_by(&visible_name(site)).map(str::to_owned))
}

fn said_by(shown: &str) -> Option<&str> {
    let words = |text: &str| text.split_whitespace().count();
    let shown = shown.trim_start();
    let (name, said, least) = match shown.strip_prefix('[') {
        Some(rest) => {
            let (name, said) = rest.split_once(']')?;
            match said.strip_prefix(':') {
                Some(said) => (name, said, 1),
                None => (name, said, 2),
            }
        }
        None => {
            // `Resource: Coal Ore` is a label.
            let (name, said) = shown.split_once(": ")?;
            let said = said.lines().next().unwrap_or_default().trim_end();
            let sentence = said.ends_with(['.', '!', '?', '…', '"', '。', '！', '？']);
            (name, if sentence { said } else { "" }, 3)
        }
    };
    let name = name.trim();
    let named = name.chars().any(char::is_alphabetic) || name.chars().all(|c| c == '?');
    let named = named && !LABELS.contains(&name.to_lowercase().as_str());
    (named && (1..=3).contains(&words(name)) && words(said) >= least).then_some(name)
}

/// Whether someone says it.
fn speaks(site: &Site) -> bool {
    speaker(site).is_some() || said_by(&visible_name(site)).is_some()
}
