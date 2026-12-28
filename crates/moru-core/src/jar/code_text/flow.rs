//! Follows every text of a jar's classes from where it is written to what
//! becomes of it.
//!
//! The code of each method is gone through once with values that stand for
//! themselves: what an instruction gives is a node, and where it goes next is
//! an edge, be it a parameter, a field, a list or a call to somebody else's
//! code. All methods together make one graph, and what becomes of a text is
//! what the ends of its ways say ([`uses`]).
//!
//! Values that others are put into, such as lists and functions, have two
//! nodes: what comes out of them, and, at the next number, what goes in. A
//! list handed to a method that fills it gets what went in there back that
//! way.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use rayon::prelude::*;

use super::opcodes::{self as op, u16_at};
use super::quick::{HashMap, HashSet};
use super::reads::{EACH, ReadKey};
use super::shape;
use super::source::{self, Made, Origin, Scripted, Source, Sources};
use super::uses::{self, Rule, Uses};
use super::values::{self, LineValue};
use crate::jar::class_file::{
    ACC_ABSTRACT, ACC_PUBLIC, ACC_STATIC, ClassFile, Field, Member, Method,
};

/// What a value holds; the number after it is what is put into it.
pub type Node = u32;

const NOTHING: Node = 0;
/// Set in the nodes of one class until those of all are put together.
const LOCAL: Node = 1 << 31;
/// Set after that where an edge starts, when it goes from a text to the
/// component that says it. Only where the component stands comes back.
const SAID: Node = 1 << 31;
/// The same for a method every kind of a thing has, where it is called on one
/// kind of it.
const KIND: Node = 1 << 30;
/// The same for what somebody gives a method who answers a command.
const ANSWER: Node = 1 << 29;
/// The nodes for what can become of a text, one for each bit of [`Uses`].
const USES: Node = 2;
/// Any colour. Compilers since Java 19 make a string of it before they join it
/// to a text, so by its type nobody would know it there.
const COLOR: Node = USES + 2 * Uses::BITS;
/// A text without a letter. Nothing becomes of it, but a value can be it.
const EMPTY: Node = COLOR + 2;
const FIRST_FREE: Node = EMPTY + 2;

/// Slots of all blocks of one method; no compiler writes a method with more.
const MAX_SLOTS: usize = 4 * 1024 * 1024;
/// How often the instructions of a method may be gone through on average
/// until its loops settle. Two or three times is usual.
const MAX_ROUNDS: usize = 64;
/// Ancestors of a class looked at for a method it has from them.
const MAX_ANCESTORS: usize = 64;
/// The sentences made of one that the code chooses words for. Somebody
/// translates each of them.
const MAX_SENTENCES: usize = 4;

/// A text as a class has it.
pub struct Text<'a> {
    /// With `\1` for each value of a joined one.
    pub text: Cow<'a, str>,
    pub class: &'a str,
    pub method: &'a str,
    /// Everything that becomes of it.
    pub uses: Uses,
    /// It is shown right where it is written, on no other way.
    pub is_direct: bool,
    /// What it is a part of, with the other parts and `\1` for values.
    pub whole: Option<String>,
    /// What the code puts into its places, the first one first.
    pub values: Vec<LineValue>,
    /// What the code calls the thing it is about.
    pub id: Option<Cow<'a, str>>,
}

/// A text that is read out of a file.
pub struct Read<'a> {
    pub origin: Origin,
    pub key: ReadKey,
    pub uses: Uses,
    /// Where it is read.
    pub class: &'a str,
    pub method: &'a str,
    /// Where it is shown first.
    pub drawn: Option<String>,
}

/// Every text written in `classes`, by class and place, and every one they
/// read out of a file.
pub fn texts<'a>(
    classes: &'a [ClassFile<'a>],
    interrupted: &(dyn Fn() -> bool + Sync),
) -> Option<Told<'a>> {
    let program = Program::new(classes);
    let found = classes
        .par_iter()
        .map(|class| (!interrupted()).then(|| Walk::new(&program, class).run()))
        .collect::<Option<Vec<_>>>()?;
    (!interrupted()).then(|| program.end(found))
}

/// What the code of a mod says.
pub struct Told<'a> {
    pub texts: Vec<Text<'a>>,
    pub reads: Vec<Read<'a>>,
    /// What it puts into lines of a language file, by their keys.
    pub values: Vec<(Cow<'a, str>, Vec<LineValue>)>,
}

#[derive(Clone, Copy)]
struct MethodAt {
    /// What it gives. The parameters follow, two numbers each.
    gives: Node,
    is_static: bool,
}

impl MethodAt {
    fn parameter(self, index: usize) -> Node {
        self.gives + 2 + 2 * index as Node
    }
}

/// The classes of a jar, and the nodes that more than one of them can name.
struct Program<'a> {
    classes: &'a [ClassFile<'a>],
    by_name: HashMap<&'a str, &'a ClassFile<'a>>,
    methods: HashMap<Member<'a>, MethodAt>,
    fields: HashMap<(&'a str, &'a str), Node>,
    /// What a function within a method makes that method return, by their
    /// outermost class: Scala throws it.
    returned: HashMap<&'a str, Node>,
    /// The classes that are values of MoLang.
    scripts: HashSet<&'a str>,
    size: Node,
}

impl<'a> Program<'a> {
    fn new(classes: &'a [ClassFile<'a>]) -> Self {
        let mut size = FIRST_FREE;
        let mut methods = HashMap::default();
        let mut fields = HashMap::default();
        for class in classes {
            for method in &class.methods {
                let member = Member {
                    owner: class.name,
                    name: method.name,
                    desc: method.desc,
                };
                let at = MethodAt {
                    gives: size,
                    is_static: method.access & ACC_STATIC != 0,
                };
                methods.insert(member, at);
                size += 2 + 2 * arguments(method.desc).count() as Node;
            }
            for field in &class.fields {
                fields.insert((class.name, field.name), size);
                size += 2;
            }
        }
        let mut returned = HashMap::default();
        if classes
            .iter()
            .any(|class| class.superclass.starts_with("scala/runtime/"))
        {
            for class in classes {
                let mut names = class.pool.classes();
                if names.any(|name| name.starts_with(SCALA_RETURN)) {
                    returned
                        .entry(super::outermost(class.name))
                        .or_insert_with(|| {
                            size += 2;
                            size - 2
                        });
                }
            }
        }
        let mut program = Program {
            classes,
            by_name: classes.iter().map(|class| (class.name, class)).collect(),
            methods,
            fields,
            returned,
            scripts: HashSet::default(),
            size,
        };
        let is_script = |class: &&ClassFile| source::is_script_value(class.name);
        if classes.iter().any(|class| is_script(&class)) {
            let is_made_from = |class: &&ClassFile<'a>| {
                let above = program.ancestors(class.name, |_| {});
                above.iter().any(is_script)
            };
            let scripts = classes.iter().filter(is_made_from);
            program.scripts = scripts.map(|class| class.name).collect();
        }
        program
    }

    /// The classes and interfaces `name` is made from, nearest first, as far
    /// as they are in the jar; `each` gets those that are not.
    fn ancestors(&self, name: &'a str, mut outside: impl FnMut(&'a str)) -> Vec<&'a ClassFile<'a>> {
        let mut seen = HashSet::default();
        let mut found = Vec::new();
        let mut next = std::collections::VecDeque::from([name]);
        while let Some(name) = next.pop_front() {
            if name.is_empty() || found.len() == MAX_ANCESTORS || !seen.insert(name) {
                continue;
            }
            match self.by_name.get(name) {
                Some(class) => {
                    found.push(*class);
                    next.push_back(class.superclass);
                    next.extend(&class.interfaces);
                }
                None => outside(name),
            }
        }
        found
    }

    /// Who does what a call says, in the jar.
    fn method(&self, call: Member<'a>) -> Option<MethodAt> {
        if let Some(at) = self.methods.get(&call) {
            return Some(*at);
        }
        self.ancestors(call.owner, |_| {}).iter().find_map(|class| {
            let inherited = Member {
                owner: class.name,
                ..call
            };
            self.methods.get(&inherited).copied()
        })
    }

    /// The class above that has the method, unless this one has it itself.
    fn has(&self, call: Member<'a>) -> Option<&'a str> {
        if self.methods.contains_key(&call) {
            return None;
        }
        let above = self.ancestors(call.owner, |_| {});
        let has = above.iter().find(|class| {
            self.methods.contains_key(&Member {
                owner: class.name,
                ..call
            })
        });
        has.map(|class| class.name)
    }

    fn field(&self, field: Member<'a>) -> Option<Node> {
        let known = self.fields.get(&(field.owner, field.name)).copied();
        known.or_else(|| {
            let ancestors = self.ancestors(field.owner, |_| {});
            let mut owners = ancestors.iter().map(|class| (class.name, field.name));
            owners.find_map(|field| self.fields.get(&field).copied())
        })
    }

    /// Leads what the first half of a loader gives to the second.
    fn halves(&self, class: &'a ClassFile<'a>, edges: &mut Vec<(Node, Node)>) {
        let at = |name, desc| {
            let owner = class.name;
            self.methods[&Member { owner, name, desc }]
        };
        for first in &class.methods {
            let read = gives(first.desc);
            let given: Vec<&str> = arguments(first.desc).collect();
            if given.len() != 2 || !is_reference(read) {
                continue;
            }
            for second in &class.methods {
                if arguments(second.desc).eq(std::iter::once(read).chain(given.iter().copied())) {
                    let second = at(second.name, second.desc).parameter(0);
                    edges.push((at(first.name, first.desc).gives, second));
                }
            }
        }
    }

    /// The edges between what a class overrides and what it overrides it
    /// with, and what the game does with methods it calls itself.
    fn inherited(&self, class: &'a ClassFile<'a>) -> Vec<(Node, Node)> {
        let mut edges = Vec::new();
        let ancestors = self.ancestors(class.name, |_| {});
        let is_debug = mixes_into(class).any(uses::is_debug_screen);
        for method in &class.methods {
            let member = Member {
                owner: class.name,
                name: method.name,
                desc: method.desc,
            };
            let at = self.methods[&member];
            let mut uses = if is_debug { uses::DEBUG } else { 0 };
            if is_text(gives(method.desc)) {
                uses |= uses::given(method.name).unwrap_or(0);
            }
            edges.extend(ends(uses).flat_map(|end| [(at.gives, end), (at.gives + 1, end)]));
            if let Some((index, uses)) = uses::filled(method.name) {
                edges.extend(ends(uses).map(|end| (at.parameter(index) + 1, end)));
            }
            if uses::is_tooltip(method.name) {
                let lines = arguments(method.desc).enumerate().filter(|(_, desc)| {
                    matches!(*desc, "Ljava/util/List;" | "Ljava/util/function/Consumer;")
                });
                edges.extend(lines.flat_map(|(index, _)| {
                    ends(uses::TOOLTIP).map(move |end| (at.parameter(index) + 1, end))
                }));
            }
            let explains = uses::is_comment(method.name);
            for index in 0..arguments(method.desc).count() {
                let parameter = at.parameter(index);
                if explains {
                    edges.extend(ends(uses::SETTING).map(|end| (parameter, end)));
                }
                edges.push((parameter + 1, parameter));
                if is_debug {
                    edges.extend(ends(uses::DEBUG).map(|end| (parameter + 1, end)));
                }
            }
            if at.is_static || method.name.starts_with('<') {
                continue;
            }
            for ancestor in &ancestors[1..] {
                let overridden = Member {
                    owner: ancestor.name,
                    ..member
                };
                if let Some(above) = self.methods.get(&overridden) {
                    edges.push((at.gives, above.gives));
                    edges.push((above.gives + 1, at.gives + 1));
                    for index in 0..arguments(method.desc).count() {
                        edges.push((above.parameter(index), at.parameter(index)));
                        edges.push((at.parameter(index) + 1, above.parameter(index) + 1));
                    }
                }
            }
        }
        for field in &class.fields {
            let at = self.fields[&(class.name, field.name)];
            edges.push((at + 1, at));
        }
        let mut is_in_halves = false;
        self.ancestors(class.name, |name| {
            is_in_halves |= source::is_in_halves(name)
        });
        if is_in_halves {
            self.halves(class, &mut edges);
        }
        edges
    }

    /// Puts together what was found in each class and says what becomes of
    /// every text.
    fn end(&self, found: Vec<Found<'a>>) -> Told<'a> {
        let mut edges: Vec<(Node, Node)> = self
            .classes
            .par_iter()
            .flat_map_iter(|class| self.inherited(class))
            .collect();
        let mut size = self.size;
        let mut texts = Vec::new();
        let mut lost: Vec<Node> = Vec::new();
        let mut files = Files::default();
        let mut values = Vec::new();
        for class in found {
            let place = |node: Node| {
                if node & LOCAL == 0 {
                    node
                } else {
                    size + (node ^ LOCAL)
                }
            };
            edges.extend(
                class
                    .edges
                    .iter()
                    .map(|&(from, to)| (place(from), place(to))),
            );
            edges.extend(
                class
                    .said
                    .iter()
                    .map(|&(text, component)| (place(text) | SAID, place(component))),
            );
            lost.extend(class.lost.into_iter().map(place));
            texts.extend(
                class
                    .texts
                    .into_iter()
                    .map(|(node, text)| (place(node), text)),
            );
            files.add(class.files, place);
            values.extend(class.values);
            size += class.size;
        }
        files.come_back(&mut edges);
        let into = Incoming::new(size, &edges);
        let mut uses = vec![0 as Uses; size as usize];
        let mut next: Vec<Node> = (0..Uses::BITS).map(|bit| USES + 2 * bit).collect();
        for (bit, &node) in next.iter().enumerate() {
            uses[node as usize] = 1 << bit;
        }
        let shown = USES + 2 * uses::SHOWN.trailing_zeros();
        // By which of the calls that show something a value gets there. Their
        // edges come behind those the game has by itself.
        let is_read = files.is_any() || self.is_marked();
        let first_site = into.of(shown).len() - files.shown.len();
        let mut by_site = vec![u32::MAX; if is_read { size as usize } else { 0 }];
        if is_read {
            for node in lost.into_iter().chain(files.stored.iter().copied()) {
                uses[node as usize] |= uses::LOST;
                next.push(node);
            }
        }
        while let Some(node) = next.pop() {
            let ends = uses[node as usize];
            for (at, &from) in into.of(node).iter().enumerate() {
                let (from, ends) = match from & (SAID | KIND | ANSWER) {
                    0 => (from, ends),
                    SAID => (from ^ SAID, ends & uses::PLACES),
                    KIND => (from ^ KIND, uses::only_of_kind(ends)),
                    _ => (from ^ ANSWER, uses::as_answer(ends)),
                };
                let known = &mut uses[from as usize];
                if *known | ends != *known {
                    let is_new = uses::of_any_kind(ends) & !uses::of_any_kind(*known);
                    if is_read && is_new & uses::SHOWN != 0 {
                        by_site[from as usize] = match node == shown {
                            true => at.checked_sub(first_site).map_or(u32::MAX, |at| at as u32),
                            false => by_site[node as usize],
                        };
                    }
                    *known |= ends;
                    next.push(from);
                }
            }
        }
        let answered = USES + 2 * uses::ANSWERED.trailing_zeros();
        let direct = into.of(shown).iter().chain(into.of(answered));
        let direct: HashSet<Node> = direct.copied().collect();
        for (node, text) in &mut texts {
            text.uses = uses::of_text(uses[*node as usize]);
            text.is_direct = direct.contains(node);
        }
        let reads = match is_read {
            true => Reading {
                program: self,
                files: &files,
                into: &into,
                uses: &uses,
                by_site: &by_site,
                is_field: match files.getters.is_empty() {
                    true => HashSet::default(),
                    false => self.fields.values().copied().collect(),
                },
                adapted: HashMap::default(),
                types: HashMap::default(),
                own_types: HashMap::default(),
            }
            .run(&texts),
            false => Vec::new(),
        };
        Told {
            texts: texts.into_iter().map(|(_, text)| text).collect(),
            reads,
            values,
        }
    }

    /// Whether annotations say that scripts or a library come to it.
    fn is_marked(&self) -> bool {
        self.classes.iter().any(|class| {
            let mut fields = class.fields.iter().flat_map(|field| &field.annotations);
            class.annotations.iter().any(|a| source::is_config(a.desc))
                || fields.any(|a| source::is_setting(a.desc))
                || class.methods.iter().any(|m| !m.annotations.is_empty())
        })
    }
}

/// What the classes do with files, each class's nodes in place.
#[derive(Default)]
struct Files<'a> {
    named: Vec<Named<'a>>,
    made: Vec<(Node, Made, Vec<Node>)>,
    folders: Vec<(Node, &'static str)>,
    filled: Vec<Filled<'a>>,
    /// Classes that are values: `Reward.class`.
    classes: Vec<(Node, &'a str)>,
    /// The same for the class of `this`, which can be any made from it.
    heirs: Vec<(Node, &'a str)>,
    /// Documents out of files in the format of the worlds.
    of_worlds: Vec<Node>,
    kinds: Vec<Kind<'a>>,
    /// The class and method of each call that shows something.
    shown: Vec<(&'a str, &'a str)>,
    /// What is put into a document.
    stored: Vec<Node>,
    /// The same where its name is written there.
    kept: Vec<(Cow<'a, str>, Node)>,
    /// What a setting is called and what it is at first, where both are
    /// written side by side: each with its class and method.
    settings: Vec<(Cow<'a, str>, Node, &'a str, &'a str)>,
    /// What a codec calls a value, and the function that gives it: each with
    /// its class and method.
    getters: Vec<(Cow<'a, str>, Node, &'a str, &'a str)>,
}

/// A text that is asked of a thing of the class `kind`, by a method that all
/// things of the class `of` have.
struct Kind<'a> {
    gives: Node,
    given: Node,
    of: &'a str,
    kind: &'a str,
}

/// A value out of a document.
struct Named<'a> {
    node: Node,
    of: Node,
    /// What it has as a name there; none for one of a list or a map.
    name: Option<Cow<'a, str>>,
    /// What is asked by, where no text is written.
    key: Node,
    /// Where a method of the mod gets the name, if one looks it up.
    by: Node,
    /// Whether it says nothing unless a file is read for it.
    is_of_worlds: bool,
    is_text: bool,
    class: &'a str,
    method: &'a str,
}

/// A document put into the fields of an object.
struct Filled<'a> {
    node: Node,
    of: Node,
    like: Node,
    class: &'a str,
    method: &'a str,
}

impl<'a> Files<'a> {
    /// What a mod keeps with an item or in the world by a name comes back by
    /// that name, and what its own method looks up by one is what that finds.
    fn come_back(&self, edges: &mut Vec<(Node, Node)>) {
        let mut by_key: HashMap<Node, Vec<Node>> = HashMap::default();
        for named in self.named.iter().filter(|named| named.key != NOTHING) {
            by_key.entry(named.key).or_default().push(named.node);
        }
        for named in self.named.iter().filter(|named| named.by != NOTHING) {
            let nodes = by_key.get(&named.by).into_iter().flatten();
            edges.extend(nodes.map(|&node| (named.node, node)));
        }
        let of_worlds = self.named.iter().filter(|named| named.is_of_worlds);
        let mut asked: HashMap<&str, Vec<Node>> = HashMap::default();
        for named in of_worlds {
            if let Some(name) = &named.name {
                asked.entry(name).or_default().push(named.node);
            }
        }
        for (name, value) in &self.kept {
            let nodes = asked.get(name.as_ref()).into_iter().flatten();
            edges.extend(nodes.map(|&node| (*value, node)));
        }
    }

    fn is_any(&self) -> bool {
        !self.named.is_empty()
            || !self.filled.is_empty()
            || !self.getters.is_empty()
            || !self.settings.is_empty()
    }

    fn add(&mut self, class: Files<'a>, place: impl Fn(Node) -> Node) {
        self.named
            .extend(class.named.into_iter().map(|named| Named {
                node: place(named.node),
                of: place(named.of),
                key: place(named.key),
                by: place(named.by),
                ..named
            }));
        self.made
            .extend(class.made.into_iter().map(|(node, made, parts)| {
                let parts = parts.into_iter().map(&place).collect();
                (place(node), made, parts)
            }));
        let folders = class.folders.into_iter();
        self.folders
            .extend(folders.map(|(node, folder)| (place(node), folder)));
        self.filled
            .extend(class.filled.into_iter().map(|filled| Filled {
                node: place(filled.node),
                of: place(filled.of),
                like: place(filled.like),
                ..filled
            }));
        let classes = class.classes.into_iter();
        self.classes
            .extend(classes.map(|(node, class)| (place(node), class)));
        let heirs = class.heirs.into_iter();
        self.heirs
            .extend(heirs.map(|(node, class)| (place(node), class)));
        self.of_worlds
            .extend(class.of_worlds.into_iter().map(&place));
        self.kinds.extend(class.kinds.into_iter().map(|kind| Kind {
            given: place(kind.given),
            ..kind
        }));
        self.shown.extend(class.shown);
        self.stored.extend(class.stored.into_iter().map(&place));
        let kept = class.kept.into_iter();
        self.kept
            .extend(kept.map(|(name, value)| (name, place(value))));
        let settings = class.settings.into_iter();
        self.settings
            .extend(settings.map(|(name, text, class, method)| (name, place(text), class, method)));
        let getters = class.getters.into_iter();
        self.getters
            .extend(getters.map(|(name, by, class, method)| (name, place(by), class, method)));
    }
}

/// Finds the texts among what is read out of files.
struct Reading<'r, 'a> {
    program: &'r Program<'a>,
    files: &'r Files<'a>,
    into: &'r Incoming,
    uses: &'r [Uses],
    by_site: &'r [u32],
    is_field: HashSet<Node>,
    /// The classes the mod reads out of files by itself, by what it reads.
    adapted: HashMap<&'a str, Node>,
    /// The values that are classes, and those that are the class of `this`.
    types: HashMap<Node, &'a str>,
    own_types: HashMap<Node, &'a str>,
}

/// Classes within classes that a file fills.
const MAX_FILLED: usize = 6;
const READS_PARTS: &str = "com/google/gson/JsonDeserializer";
/// What gets on the screen. The game shows what it finds no translation for
/// as it is, and whoever writes a file knows that.
pub const SHOWN: Uses = uses::SHOWN | uses::WRITTEN | uses::KEY;
/// What a program does with a text.
const FOR_PROGRAMS: Uses = uses::READ | uses::COMPARED | uses::FORMAT;

impl<'a> Reading<'_, 'a> {
    fn run(mut self, texts: &[(Node, Text<'a>)]) -> Vec<Read<'a>> {
        self.adapted = self.adapters();
        let files = self.files;
        self.types = files.classes.iter().copied().collect();
        self.own_types = files.heirs.iter().copied().collect();
        let mut sources = Sources {
            named: files
                .named
                .iter()
                .map(|named| {
                    let any = (named.key != NOTHING).then_some(EACH);
                    (named.node, (named.of, named.name.as_deref().or(any)))
                })
                .collect(),
            made: files
                .made
                .iter()
                .map(|(node, made, parts)| (*node, (*made, parts.as_slice())))
                .collect(),
            folders: files.folders.iter().copied().collect(),
            texts,
            ..Sources::default()
        };
        sources.open = self.open();
        self.ask_for_names(&mut sources);
        for filled in &files.filled {
            for class in self.classes(filled.like, None, None) {
                let mut fields = Vec::new();
                self.fields(class, &mut Vec::new(), &mut Vec::new(), &mut fields);
                sources.filled.extend(fields.iter().map(|(node, _)| node));
            }
        }
        let mut found = Vec::new();
        let components = self.components();
        let kinds = self.kinds();
        let mut say = |node: Node, origins: &[Origin], key: Option<ReadKey>, class, method| {
            let mut uses = self.uses[node as usize];
            // Of most things of its class nobody ever sees it.
            if uses & SHOWN == 0 && uses & uses::OF_KIND != 0 && kinds.get(&node) == Some(&false) {
                return;
            }
            uses = uses::of_any_kind(uses);
            // Whoever makes a component of it wants somebody to read it.
            if components.contains(&node) {
                uses |= uses::WRITTEN;
            }
            // Of what goes where nobody can follow it nothing is said.
            if uses & SHOWN == 0 && (uses & FOR_PROGRAMS == 0 || uses & uses::LOST != 0) {
                return;
            }
            let drawn = (uses & SHOWN != 0)
                .then(|| files.shown.get(self.by_site[node as usize] as usize))
                .flatten();
            for origin in origins {
                let key = key.clone().unwrap_or_else(|| origin.key());
                let is_all = matches!(&key, ReadKey::Text);
                // What shows a text and also reads a document reads two files.
                let is_document = uses & uses::DOCUMENT != 0 && uses & uses::SHOWN == 0;
                if is_all
                    && (is_document || origin.path.as_deref().is_none_or(source::is_structured))
                {
                    continue;
                }
                if origin.path.is_none()
                    && matches!(&key, ReadKey::Field(names) if names.iter().all(|name| name == EACH))
                {
                    continue;
                }
                found.push(Read {
                    origin: origin.clone(),
                    key,
                    uses,
                    class,
                    method,
                    drawn: drawn.map(|(class, method)| format!("{class}.{method}")),
                });
            }
        };
        let mut made_from: HashMap<&str, Vec<&'a ClassFile<'a>>> = HashMap::default();
        let mut own_methods: HashMap<&str, HashSet<Node>> = HashMap::default();
        let mut same = None;
        // What reads a part of a document gets it from what reads all of it.
        let mut handed: HashMap<Node, Vec<Origin>> = HashMap::default();
        for reads_parts in [false, true] {
            if reads_parts && !handed.is_empty() {
                sources.look_for(None);
                sources.hand(std::mem::take(&mut handed));
            }
            let now = files.filled.iter();
            for filled in now.filter(|filled| self.reads_parts(filled.class) == reads_parts) {
                let heirs = made_from
                    .entry(filled.class)
                    .or_insert_with(|| self.made_from(filled.class));
                // Each class of settings has a file of its own, if one of its
                // methods says which.
                let own = own_methods
                    .entry(filled.class)
                    .or_insert_with(|| self.gives_of(filled.class));
                let is_theirs = |node| self.own_types.contains_key(&node) || own.contains(&node);
                let heirs = match !heirs.is_empty()
                    && sources.leads_to(self.into, [filled.of, filled.like], is_theirs)
                {
                    true => heirs.as_slice(),
                    false => &[],
                };
                let each = heirs.iter().map(|&heir| Some(heir));
                for heir in each.chain(heirs.is_empty().then_some(None)) {
                    sources.look_for(heir.map(|heir| {
                        let same = same.get_or_insert_with(|| Rc::new(self.same_methods()));
                        self.heir(heir, Rc::clone(same))
                    }));
                    let classes = self.classes(filled.like, heir, sources.heir.as_ref());
                    if classes.is_empty() {
                        continue;
                    }
                    let origins = sources.origins(self.into, filled.of);
                    let mut fields = Vec::new();
                    let mut around = Vec::new();
                    for class in classes {
                        self.fields(class, &mut around, &mut Vec::new(), &mut fields);
                    }
                    for (node, names) in fields {
                        let inside: Vec<Origin> =
                            origins.iter().map(|origin| origin.with(&names)).collect();
                        say(node, &inside, None, filled.class, filled.method);
                        if !reads_parts && self.adapted.values().any(|&part| part == node) {
                            handed.entry(node).or_default().extend(inside);
                        }
                    }
                }
            }
        }
        sources.look_for(None);
        let given_on: Vec<Origin> = files
            .of_worlds
            .iter()
            .filter(|&&node| self.uses[node as usize] & uses::LOST != 0)
            .flat_map(|&node| sources.origins(self.into, node))
            .filter(|origin| origin.path.is_some())
            .collect();
        for named in &files.named {
            let uses = uses::of_any_kind(self.uses[named.node as usize]);
            if named.is_text && uses & (SHOWN | FOR_PROGRAMS) != 0 || uses & uses::WRITTEN != 0 {
                let mut origins = sources.origins(self.into, named.node);
                if named.is_of_worlds && !origins.iter().any(|origin| origin.is_read) {
                    // The game reads it out of what the mod gives it.
                    let keys: Vec<Vec<String>> =
                        origins.drain(..).map(|origin| origin.keys).collect();
                    let given = given_on.iter();
                    origins = given
                        .flat_map(|file| keys.iter().map(|keys| file.with(keys)))
                        .collect();
                } else if named.is_of_worlds {
                    origins.retain(|origin| origin.is_read);
                } else {
                    self.in_folders(named.class, &mut origins);
                }
                say(named.node, &origins, None, named.class, named.method);
            }
        }
        for class in self.program.classes {
            let is_filled = class.annotations.iter().any(|a| source::is_config(a.desc));
            let mut fields = Vec::new();
            self.settings(class, is_filled, &mut fields);
            for (node, names) in fields {
                let inside = [Origin::default().with(&names)];
                say(node, &inside, None, class.name, "<init>");
            }
        }
        // Where the code shows what a setting is at first, it shows what
        // somebody writes there.
        for (name, text, class, method) in &files.settings {
            if self.uses[*text as usize] & uses::SHOWN != 0 {
                let inside = [Origin::default().with(&[name.to_string()])];
                say(*text, &inside, None, *class, *method);
            }
        }
        // What codecs are for the code doesn't say, only which files it opens.
        let opened = match files.getters.is_empty() {
            true => Vec::new(),
            false => sources.folders(self.into),
        };
        for (name, by, class, method) in &files.getters {
            let names = [name.to_string()];
            let mut inside = vec![Origin::default().with(&names)];
            self.in_folders(class, &mut inside);
            if inside.iter().all(|way| way.path.is_none()) {
                inside.extend(opened.iter().map(|file| file.with(&names)));
            }
            for node in self.fields_behind(*by) {
                say(node, &inside, None, *class, *method);
            }
        }
        let handed = self.handed_to_scripts();
        let casts = self.casts();
        for class in self.program.classes {
            let is_handed = handed.contains(class.name);
            for method in &class.methods {
                let called = method.annotations.iter().find_map(|annotation| {
                    Some((
                        source::scripted(annotation.desc)?,
                        annotation.values.as_slice(),
                    ))
                });
                let is_open = is_handed
                    && method.access & (ACC_PUBLIC | ACC_STATIC) == ACC_PUBLIC
                    && !method.name.starts_with('<');
                let Some((kind, values)) = called.or(is_open.then_some((Scripted::Called, &[])))
                else {
                    continue;
                };
                let given = values.iter().find_map(|(name, value)| match value {
                    crate::jar::class_file::Value::Text(text)
                        if *name == "value" && !text.is_empty() =>
                    {
                        Some(text.as_ref())
                    }
                    _ => None,
                });
                let mut name = given.unwrap_or(method.name).to_owned();
                if kind == Scripted::Set {
                    name.push('=');
                }
                let of_class = class
                    .annotations
                    .iter()
                    .find(|annotation| source::names_class(annotation.desc));
                let on = of_class.and_then(|annotation| {
                    annotation.values.iter().find_map(|(_, value)| match value {
                        crate::jar::class_file::Value::Text(text) => Some(text.to_string()),
                        _ => None,
                    })
                });
                let is_expansion = method.access & ACC_STATIC != 0
                    && of_class.is_some_and(|annotation| annotation.desc.contains("Expansion"));
                let at = self.program.methods[&Member {
                    owner: class.name,
                    name: method.name,
                    desc: method.desc,
                }];
                for (index, argument) in arguments(method.desc).enumerate() {
                    let node = match casts.get(class_of(argument)) {
                        Some(&text) => text,
                        None if is_text(argument) || is_component(argument) => at.parameter(index),
                        None => continue,
                    };
                    let Some(arg) = index.checked_sub(usize::from(is_expansion)) else {
                        continue;
                    };
                    let key = ReadKey::Call {
                        on: on.clone(),
                        name: name.clone(),
                        arg,
                    };
                    let nowhere = [Origin::default()];
                    say(node, &nowhere, Some(key), class.name, method.name);
                }
            }
        }
        found
    }

    /// Finds out which names the methods that look up whatever they are given
    /// are given.
    fn ask_for_names<'s>(&'s self, sources: &mut Sources<'s>) {
        const MANY: usize = 24;
        let named = &self.files.named;
        let by_others: HashSet<Node> = named.iter().map(|named| named.by).collect();
        let mut known: HashMap<Node, Vec<&str>> = HashMap::default();
        for named in named.iter().filter(|named| named.key != NOTHING) {
            let names = known.entry(named.key);
            let names = names.or_insert_with_key(|&key| sources.written(self.into, key));
            if names.is_empty() {
                continue;
            }
            if by_others.contains(&named.key) || names.len() > MANY {
                sources.general.insert(named.node);
            } else {
                sources.asked.insert(named.node, names.clone());
            }
        }
    }

    /// Whether a class of the mod reads what a library finds in a document.
    fn reads_parts(&self, class: &str) -> bool {
        let class = self.program.by_name.get(class);
        class.is_some_and(|class| class.interfaces.contains(&READS_PARTS))
    }

    /// The classes that a file has a text or something else for, with a class
    /// of the mod that reads it, by what that one is given.
    fn adapters(&self) -> HashMap<&'a str, Node> {
        let mut found = HashMap::default();
        for class in self.program.classes {
            if !class.interfaces.contains(&READS_PARTS) {
                continue;
            }
            for method in class.methods.iter().filter(|m| m.name == "deserialize") {
                let made = class_of(gives(method.desc));
                if arguments(method.desc).next() == Some("Lcom/google/gson/JsonElement;")
                    && self.program.by_name.contains_key(made)
                {
                    let at = self.program.methods[&Member {
                        owner: class.name,
                        name: method.name,
                        desc: method.desc,
                    }];
                    found.insert(made, at.parameter(0));
                }
            }
        }
        found
    }

    /// Whether what a value says of things of one kind is said of most kinds,
    /// for the values that a method all of them have gives.
    fn kinds(&self) -> HashMap<Node, bool> {
        const FEW: usize = 4;
        const STEPS: usize = 64;
        let mut seen_of: HashMap<Node, (&str, HashSet<&str>)> = HashMap::default();
        for kind in &self.files.kinds {
            if uses::of_any_kind(self.uses[kind.given as usize]) & SHOWN == 0 {
                continue;
            }
            let (_, seen) = seen_of
                .entry(kind.gives)
                .or_insert_with(|| (kind.of, HashSet::default()));
            seen.insert(kind.kind);
        }
        let mut found = HashMap::default();
        let mut made_from: HashMap<&str, usize> = HashMap::default();
        for class in self.program.classes.iter().filter(|_| !seen_of.is_empty()) {
            if class.access & ACC_ABSTRACT == 0 {
                for above in self.program.ancestors(class.name, |_| {}) {
                    *made_from.entry(above.name).or_default() += 1;
                }
            }
        }
        for (gives, (of, seen)) in seen_of {
            let all = made_from.get(of).copied().unwrap_or(0);
            let is_most = all < FEW || seen.len() * 2 >= all;
            let mut before = HashSet::default();
            let mut next = vec![gives];
            while let Some(node) = next.pop() {
                if before.len() < STEPS && before.insert(node) {
                    next.extend(self.into.plain(node));
                }
            }
            for node in before {
                // One that says it of most kinds is enough.
                *found.entry(node).or_insert(false) |= is_most;
            }
        }
        found
    }

    /// The methods that give a text and that this mod only declares, by what
    /// they give. Whoever makes a class from it says the text.
    fn open(&self) -> HashMap<Node, String> {
        let mut found = HashMap::default();
        for class in self.program.classes {
            for method in &class.methods {
                if method.code.is_some()
                    || class.access & ACC_PUBLIC == 0
                    || gives(method.desc) != "Ljava/lang/String;"
                    || arguments(method.desc).next().is_some()
                {
                    continue;
                }
                let at = self.program.methods[&Member {
                    owner: class.name,
                    name: method.name,
                    desc: method.desc,
                }];
                found.insert(at.gives, format!("<{}.{}>", class.name, method.name));
            }
        }
        found
    }

    /// The fields that hold components, or lists of them, and the components
    /// a script gives.
    fn components(&self) -> HashSet<Node> {
        let mut found = HashSet::default();
        for class in self.program.classes {
            for method in &class.methods {
                let mut said = method.annotations.iter();
                if !said.any(|annotation| source::scripted(annotation.desc).is_some()) {
                    continue;
                }
                let at = self.program.methods[&Member {
                    owner: class.name,
                    name: method.name,
                    desc: method.desc,
                }];
                let given = arguments(method.desc).enumerate();
                let given = given.filter(|(_, argument)| is_component(argument));
                found.extend(given.map(|(index, _)| at.parameter(index)));
            }
        }
        if self.files.getters.is_empty() && self.files.filled.is_empty() {
            return found;
        }
        let texts: HashSet<&str> = self
            .program
            .classes
            .iter()
            .filter(|class| self.is_text_itself(class))
            .map(|class| class.name)
            .collect();
        let holds_one = |field: &&Field| {
            is_component(field.desc)
                || texts.contains(class_of(field.desc))
                || classes_in(field.signature).into_iter().any(|class| {
                    class.starts_with("net/minecraft/") && is_component(class)
                        || texts.contains(class)
                })
        };
        for class in self.program.classes {
            let held = class.fields.iter().filter(holds_one);
            found.extend(held.map(|field| self.program.fields[&(class.name, field.name)]));
        }
        found
    }

    /// Whether a class is nothing but a text for the screen: a component, or
    /// the text one is made of.
    fn is_text_itself(&self, class: &ClassFile) -> bool {
        let mut fields = class.fields.iter().filter(|f| f.access & ACC_STATIC == 0);
        let shows = |field: &Field| {
            let node = self.program.fields[&(class.name, field.name)];
            is_component(field.desc)
                || field.desc == "Ljava/lang/String;" && self.uses[node as usize] & SHOWN != 0
        };
        match (fields.next(), fields.next(), fields.next()) {
            (Some(one), None, None) => shows(one),
            (Some(one), Some(other), None) => shows(one) && shows(other),
            _ => false,
        }
    }

    /// The fields that a library fills with the settings of a mod, going by
    /// its annotations: of the whole class, or of each field.
    fn settings(
        &self,
        class: &'a ClassFile<'a>,
        is_filled: bool,
        found: &mut Vec<(Node, Vec<String>)>,
    ) {
        for field in &class.fields {
            let is_one = field.annotations.iter().any(|a| source::is_setting(a.desc));
            if !is_filled && !is_one {
                continue;
            }
            self.field(class, field, &mut vec![class.name], &mut Vec::new(), found);
        }
    }

    /// The classes whose objects a script gets to call whatever it likes: what
    /// the methods it calls first give it.
    fn handed_to_scripts(&self) -> HashSet<&'a str> {
        let mut handed = HashSet::default();
        let mut next: Vec<&'a str> = Vec::new();
        let given = |method: &Method<'a>| class_of(gives(method.desc));
        for class in self.program.classes {
            let called = class.methods.iter().filter(|method| {
                let mut said = method.annotations.iter();
                said.any(|annotation| source::is_of_any_script(annotation.desc))
            });
            next.extend(called.map(given));
        }
        while let Some(name) = next.pop() {
            let Some(class) = self.program.by_name.get(name) else {
                continue;
            };
            if handed.insert(class.name) {
                let open = class.methods.iter().filter(|m| m.access & ACC_PUBLIC != 0);
                next.extend(open.map(given));
            }
        }
        handed
    }

    /// The classes a script gives a text for, and the text they are made of.
    fn casts(&self) -> HashMap<&'a str, Node> {
        let mut found = HashMap::default();
        for class in self.program.classes {
            for method in &class.methods {
                let mut said = method.annotations.iter();
                if !said.any(|annotation| source::is_caster(annotation.desc))
                    || !arguments(method.desc).eq(["Ljava/lang/String;"])
                    || is_text(gives(method.desc))
                {
                    continue;
                }
                let at = self.program.methods[&Member {
                    owner: class.name,
                    name: method.name,
                    desc: method.desc,
                }];
                found.insert(class_of(gives(method.desc)), at.parameter(0));
            }
        }
        found
    }

    /// Says in which folders the files are that the game reads for a class of
    /// this kind, where the code doesn't.
    fn in_folders(&self, class: &'a str, origins: &mut Vec<Origin>) {
        if origins.iter().any(|origin| origin.path.is_some()) {
            return;
        }
        let mut folders: &[&str] = &[];
        self.program.ancestors(class, |name| {
            if let Some(known) = source::read_for(name) {
                folders = known;
            }
        });
        if folders.is_empty() {
            return;
        }
        let ways = std::mem::take(origins);
        origins.extend(
            ways.iter()
                .flat_map(|way| folders.iter().map(|folder| way.out_of(folder))),
        );
    }

    /// The fields that a function gives the value of: `title` for
    /// `Reward::title`.
    fn fields_behind(&self, function: Node) -> Vec<Node> {
        const STEPS: usize = 12;
        let mut found = Vec::new();
        let mut seen = HashSet::default();
        let mut next = std::collections::VecDeque::from([function]);
        while let Some(node) = next.pop_front() {
            if seen.len() > STEPS || !seen.insert(node) {
                continue;
            }
            if self.is_field.contains(&node) {
                found.push(node);
            } else {
                next.extend(self.into.plain(node));
            }
        }
        found
    }

    /// The classes of the jar that a value stands for: `Reward[].class`, or
    /// the types in a `TypeToken`.
    /// `heir` is the class it is asked for, where that matters.
    fn classes(
        &self,
        like: Node,
        heir: Option<&'a ClassFile<'a>>,
        has: Option<&source::Heir>,
    ) -> Vec<&'a ClassFile<'a>> {
        let mut found: Vec<&'a ClassFile<'a>> = Vec::new();
        let mut seen = HashSet::default();
        let mut next = vec![like];
        while let Some(node) = next.pop() {
            if seen.len() > MAX_ANCESTORS || !seen.insert(node) {
                continue;
            }
            if let Some(&of) = self.own_types.get(&node) {
                match heir.filter(|heir| self.is_heir(heir, of)) {
                    Some(heir) => found.push(heir),
                    None => {
                        let classes = self.program.classes.iter();
                        found.extend(classes.filter(|&class| self.is_heir(class, of)));
                    }
                }
                continue;
            }
            let Some(name) = self.types.get(&node) else {
                match has {
                    Some(has) => has.before(self.into, node, &mut next),
                    None => next.extend(self.into.plain(node)),
                }
                continue;
            };
            let name = class_of(name.trim_start_matches('['));
            let Some(class) = self.program.by_name.get(name) else {
                continue;
            };
            let names = match class.superclass.ends_with("/TypeToken") {
                true => classes_in(class.signature),
                false => vec![name],
            };
            let classes = names
                .iter()
                .filter_map(|name| self.program.by_name.get(name));
            found.extend(classes);
        }
        found
    }

    /// The classes made from `of`, with itself, as far as there can be objects
    /// of them; none when there are no others.
    fn made_from(&self, of: &str) -> Vec<&'a ClassFile<'a>> {
        const MANY: usize = 400;
        let classes = self.program.classes.iter();
        let made: Vec<_> = classes
            .filter(|class| class.access & ACC_ABSTRACT == 0 && self.is_heir(class, of))
            .collect();
        match made.as_slice() {
            [one] if one.name == of => Vec::new(),
            made if made.len() > MANY => Vec::new(),
            _ => made,
        }
    }

    /// What the methods of objects of a class give.
    fn gives_of(&self, class: &'a str) -> HashSet<Node> {
        let line = self.program.ancestors(class, |_| {});
        let methods = line.iter().flat_map(|class| {
            class.methods.iter().map(|method| {
                self.program.methods[&Member {
                    owner: class.name,
                    name: method.name,
                    desc: method.desc,
                }]
            })
        });
        let methods = methods.filter(|at| !at.is_static);
        methods.map(|at| at.gives).collect()
    }

    /// A number for all methods that can stand for each other.
    fn same_methods(&self) -> HashMap<Node, u32> {
        let mut numbers: HashMap<(&str, &str), u32> = HashMap::default();
        let mut found = HashMap::default();
        for (member, at) in &self.program.methods {
            if !at.is_static && !member.name.starts_with('<') {
                let next = numbers.len() as u32;
                let number = numbers.entry((member.name, member.desc)).or_insert(next);
                found.insert(at.gives, *number);
            }
        }
        found
    }

    fn heir(&self, class: &'a ClassFile<'a>, same: Rc<HashMap<Node, u32>>) -> source::Heir {
        let line = self.program.ancestors(class.name, |_| {});
        let methods = || {
            line.iter().flat_map(|class| {
                class.methods.iter().filter_map(|method| {
                    let at = self.program.methods[&Member {
                        owner: class.name,
                        name: method.name,
                        desc: method.desc,
                    }];
                    (!at.is_static).then_some((method, at.gives))
                })
            })
        };
        let mut nearest: HashMap<(&str, &str), Node> = HashMap::default();
        for (method, gives) in methods().filter(|(method, _)| method.code.is_some()) {
            nearest.entry((method.name, method.desc)).or_insert(gives);
        }
        let own = methods().filter_map(|(method, gives)| {
            let own = nearest.get(&(method.name, method.desc))?;
            Some((gives, *own))
        });
        source::Heir {
            gives: own.collect(),
            same,
        }
    }

    fn is_heir(&self, class: &'a ClassFile<'a>, of: &str) -> bool {
        let mut above = vec![class];
        let mut at = 0;
        while let Some(&class) = above.get(at).filter(|_| at < MAX_ANCESTORS) {
            if class.name == of {
                return true;
            }
            let names = std::iter::once(&class.superclass).chain(&class.interfaces);
            above.extend(names.filter_map(|name| self.program.by_name.get(name)));
            at += 1;
        }
        false
    }

    /// The fields of `class` that can hold a text, and the names those have in
    /// a file that fills it, with the fields of what is in it.
    fn fields(
        &self,
        class: &'a ClassFile<'a>,
        around: &mut Vec<&'a str>,
        names: &mut Vec<String>,
        found: &mut Vec<(Node, Vec<String>)>,
    ) {
        const TRANSIENT: u16 = 0x0080;
        if around.len() > MAX_FILLED || around.contains(&class.name) {
            return;
        }
        around.push(class.name);
        let above = self.program.ancestors(class.name, |_| {});
        for of in above {
            for field in &of.fields {
                if field.access & (ACC_STATIC | TRANSIENT) == 0 {
                    self.field(of, field, around, names, found);
                }
            }
        }
        around.pop();
    }

    fn field(
        &self,
        of: &'a ClassFile<'a>,
        field: &'a Field<'a>,
        around: &mut Vec<&'a str>,
        names: &mut Vec<String>,
        found: &mut Vec<(Node, Vec<String>)>,
    ) {
        names.push(name_in_file(field).to_owned());
        let is_map = field.desc.ends_with("Map;");
        if is_map {
            names.push(EACH.to_owned());
        }
        let types = match field.signature {
            "" => field.desc,
            signature => signature,
        };
        if types.contains("Ljava/lang/String;")
            || types.contains("Lcom/google/gson/Json")
            || is_component(field.desc)
        {
            let node = self.program.fields[&(of.name, field.name)];
            found.push((node, names.clone()));
        }
        for name in classes_in(types) {
            if let Some(&given) = self.adapted.get(name) {
                found.push((given, names.clone()));
            } else if let Some(class) = self.program.by_name.get(name) {
                self.fields(class, around, names, found);
            }
        }
        names.truncate(names.len() - 1 - usize::from(is_map));
    }
}

/// What a field is called in the file it is read from.
fn name_in_file<'f>(field: &'f Field<'_>) -> &'f str {
    let named = field.annotations.iter().find(|annotation| {
        annotation.desc == source::SERIALIZED_NAME || annotation.desc == source::SETTING_NAME
    });
    let given = named.and_then(|annotation| {
        annotation
            .values
            .iter()
            .find_map(|(name, value)| match value {
                crate::jar::class_file::Value::Text(text) if *name == "value" => {
                    Some(text.as_ref())
                }
                _ => None,
            })
    });
    given.unwrap_or(field.name)
}

/// The names of the classes in a type: both in
/// `Ljava/util/List<Lsample/Reward;>;`.
fn classes_in(types: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = types;
    while let Some(at) = rest.find(['L', 'T']) {
        let name = &rest[at + 1..];
        let Some(end) = name.find([';', '<']) else {
            break;
        };
        if rest.as_bytes()[at] == b'L' {
            found.push(&name[..end]);
        }
        rest = &name[end..];
    }
    found
}

/// The edges of the graph by where they end.
pub struct Incoming {
    starts: Vec<u32>,
    from: Vec<Node>,
}

impl Incoming {
    fn new(size: Node, edges: &[(Node, Node)]) -> Self {
        let mut starts = vec![0; size as usize + 1];
        for &(_, to) in edges {
            starts[to as usize + 1] += 1;
        }
        for at in 1..starts.len() {
            starts[at] += starts[at - 1];
        }
        let mut free = starts.clone();
        let mut from = vec![NOTHING; edges.len()];
        for &(start, to) in edges {
            let place = &mut free[to as usize];
            from[*place as usize] = start;
            *place += 1;
        }
        Incoming { starts, from }
    }

    fn of(&self, node: Node) -> &[Node] {
        let node = node as usize;
        &self.from[self.starts[node] as usize..self.starts[node + 1] as usize]
    }

    /// The values that `node` can be, without the texts it only says.
    pub fn plain(&self, node: Node) -> impl Iterator<Item = Node> {
        let from = self.of(node).iter().copied();
        from.filter(|from| from & SAID == 0)
            .map(|from| from & !(KIND | ANSWER))
    }
}

/// The texts a class gives another mod's class it is made from, each with the
/// method that asks for it.
pub fn given<'c>(
    class: &'c ClassFile<'_>,
) -> impl Iterator<Item = (&'c str, &'c str, Cow<'c, str>)> {
    class.methods.iter().filter_map(|method| {
        let is_one = method.access & ACC_STATIC == 0 && method.desc == "()Ljava/lang/String;";
        let code = method.code.as_ref().filter(|_| is_one)?;
        // `return "alexsmobs:book/animal_dictionary/";` and nothing else.
        let text = match *code.bytes {
            [op::LDC, index, op::ARETURN] => u16::from(index),
            [op::LDC_W, high, low, op::ARETURN] => u16::from_be_bytes([high, low]),
            _ => return None,
        };
        let text = class.pool.text(text)?;
        text.contains('/')
            .then_some((class.superclass, method.name, text))
    })
}

/// The classes a mixin goes into.
fn mixes_into<'c>(class: &'c ClassFile<'_>) -> impl Iterator<Item = &'c str> {
    use crate::jar::class_file::Value;
    let values = class
        .annotations
        .iter()
        .filter(|annotation| annotation.desc == super::MIXIN)
        .flat_map(|annotation| annotation.values.iter());
    values
        .flat_map(|(_, value)| value.each())
        .filter_map(|value| match value {
            Value::Text(name) => Some(name.as_ref()),
            Value::Class(desc) => Some(desc.trim_start_matches('L').trim_end_matches(';')),
            _ => None,
        })
}

fn ends(mut uses: Uses) -> impl Iterator<Item = Node> {
    std::iter::from_fn(move || {
        let bit = (uses != 0).then(|| uses.trailing_zeros())?;
        uses &= uses - 1;
        Some(USES + 2 * bit)
    })
}

/// The descriptors of a method's arguments.
fn arguments(desc: &str) -> impl Iterator<Item = &str> {
    let mut rest = desc.strip_prefix('(').unwrap_or_default();
    std::iter::from_fn(move || {
        let start = rest.find(|c| c != '[')?;
        let end = match rest.as_bytes()[start] {
            b'L' => rest.find(';')? + 1,
            b')' => return None,
            _ => start + rest[start..].chars().next()?.len_utf8(),
        };
        let argument = &rest[..end];
        rest = &rest[end..];
        Some(argument)
    })
}

fn is_reference(desc: &str) -> bool {
    desc.starts_with(['L', '['])
}

/// How many places of the stack a value takes.
fn places(desc: &str) -> usize {
    match desc.as_bytes().first() {
        Some(b'V') | None => 0,
        Some(b'J' | b'D') => 2,
        _ => 1,
    }
}

/// A class's name without what a descriptor has around it; an array keeps
/// its brackets.
fn class_of(desc: &str) -> &str {
    match desc.strip_prefix('L') {
        Some(name) => name.trim_end_matches(';'),
        None => desc,
    }
}

#[derive(Default)]
struct Found<'a> {
    /// How many nodes it has of its own.
    size: Node,
    edges: Vec<(Node, Node)>,
    /// The texts and components that components are made of.
    said: Vec<(Node, Node)>,
    texts: Vec<(Node, Text<'a>)>,
    /// What goes into methods outside the jar that are not known here.
    lost: Vec<Node>,
    files: Files<'a>,
    values: Vec<(Cow<'a, str>, Vec<LineValue>)>,
}

struct Argument<'a> {
    desc: &'a str,
    /// A text, or something that texts are in.
    is_text: bool,
    is_component: bool,
}

enum Does {
    Own(MethodAt),
    Known(Rule),
    Unknown,
}

/// A call, as the constant that names it says.
struct Call<'a> {
    member: Member<'a>,
    arguments: Vec<Argument<'a>>,
    gives: &'a str,
    does: Does,
    /// The class that has the method, where it is asked for the text of a
    /// thing of a narrower kind.
    has: Option<&'a str>,
    /// Where it puts what it is given, for one outside the jar.
    place: Uses,
    /// What it does with a file.
    source: Option<Source>,
    special: Option<Special>,
    /// What it gives, where that can go into a line of a language file.
    value: LineValue,
    /// Which of its arguments are the key of such a line and the values.
    line: Option<(usize, usize)>,
    /// Whether it gets more than one text, and does nothing known with them.
    is_group: bool,
    /// Whether that is a mod's own way to say what is in its settings:
    /// `builder.stringEntry("greeting", "Hello!")`.
    is_setting: bool,
}

/// What goes into a text at one of its places.
#[derive(Clone)]
struct Put {
    node: Node,
    kind: LineValue,
}

/// Calls that do more than pass a text on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Special {
    /// Leaves a method from within a function, see [`SCALA_RETURN`].
    ScalaReturn,
    /// Puts something into an item under what it gets first, or takes it out.
    Keeps { is_kept: bool },
    /// Makes one of the game's loaders of data.
    Loader,
    /// Ends a text built piece by piece.
    Built,
    /// `getClass()`.
    OwnClass,
}

impl Special {
    fn of(owner: &str, name: &str) -> Option<Special> {
        match name {
            "toString" => matches!(owner, "java/lang/StringBuilder" | "java/lang/StringBuffer")
                .then_some(Special::Built),
            "getClass" => Some(Special::OwnClass),
            _ if owner.starts_with(SCALA_RETURN) => Some(Special::ScalaReturn),
            "<init>" => source::is_data_loader(owner).then_some(Special::Loader),
            _ => source::keeps(owner, name).map(|is_kept| Special::Keeps { is_kept }),
        }
    }
}

/// Goes through the methods of one class.
struct Walk<'p, 'a> {
    program: &'p Program<'a>,
    class: &'a ClassFile<'a>,
    is_debug: bool,
    /// Whether what the class shows is the answer to a command.
    answers: bool,
    found: Found<'a>,
    calls: HashMap<u16, Rc<Call<'a>>>,
    method: &'a str,
    /// The nodes an instruction made, so that going through it again makes no
    /// others.
    made: HashMap<(usize, u8), Node>,
    /// The parts of each builder and component, in the order one block of the
    /// code adds them.
    parts: HashMap<(Node, usize), Vec<(usize, Node)>>,
    /// What one block of the code puts into each array of texts it makes.
    arrays: HashMap<(Node, usize), Vec<(usize, Node)>>,
    /// The lists among what has parts, where each part is a line.
    lists: HashSet<Node>,
    /// Those a text is built with.
    builders: HashSet<Node>,
    /// What is put into texts that are built piece by piece, and into which.
    appended: Vec<(Node, Node)>,
    /// What each value can be that more than one way leads to.
    chosen: HashMap<Node, Vec<Node>>,
    /// The text each document is read from that the code has as a text.
    contents: HashMap<Node, Node>,
    /// What the values of codecs are called in a file.
    entries: HashMap<Node, Cow<'a, str>>,
    /// What is in each array of values, and where that is put in.
    values: HashMap<Node, Vec<(usize, Put)>>,
    /// What calls gave that is still on the stack, by how high that is with it.
    kinds: Vec<(usize, LineValue)>,
    /// What goes into the places of each text.
    puts: Vec<(Node, Vec<Put>)>,
    /// The same for lines of a language file, by their keys.
    lines: Vec<(Cow<'a, str>, Vec<Put>)>,
    /// What can be something else too that nobody knows.
    unsure: Vec<Node>,
    /// What one call gets together, and `NOTHING` behind it.
    groups: Vec<Node>,
    block: usize,
}

/// Which values the stack and the local variables have where a block begins.
struct Entry {
    slots: Vec<Node>,
    /// Slots whose node was made for this block, because more than one value
    /// can be in them.
    joined: Vec<bool>,
}

/// One method while its blocks are gone through.
struct Blocks<'c> {
    code: &'c [u8],
    locals: usize,
    /// Which block begins at a place of the code.
    at: Vec<u32>,
    entries: Vec<Option<Entry>>,
    next: BTreeSet<usize>,
}

const NO_BLOCK: u32 = u32::MAX;
/// What Scala leaves a method with from within a function.
const SCALA_RETURN: &str = "scala/runtime/NonLocalReturnControl";

impl<'p, 'a> Walk<'p, 'a> {
    fn new(program: &'p Program<'a>, class: &'a ClassFile<'a>) -> Self {
        Walk {
            program,
            class,
            is_debug: mixes_into(class).any(uses::is_debug_screen),
            answers: source::is_command(class.name),
            found: Found::default(),
            calls: HashMap::default(),
            method: "",
            made: HashMap::default(),
            parts: HashMap::default(),
            arrays: HashMap::default(),
            lists: HashSet::default(),
            builders: HashSet::default(),
            appended: Vec::new(),
            chosen: HashMap::default(),
            contents: HashMap::default(),
            entries: HashMap::default(),
            values: HashMap::default(),
            kinds: Vec::new(),
            puts: Vec::new(),
            lines: Vec::new(),
            unsure: Vec::new(),
            groups: Vec::new(),
            block: 0,
        }
    }

    fn run(mut self) -> Found<'a> {
        for index in 0..self.class.methods.len() {
            self.method = self.class.methods[index].name;
            self.made.clear();
            self.parts.clear();
            self.arrays.clear();
            self.lists.clear();
            self.chosen.clear();
            self.contents.clear();
            self.entries.clear();
            self.values.clear();
            self.unsure.clear();
            let first = self.found.texts.len();
            let first_said = self.found.said.len();
            // A method that can't be read is one whose texts nobody finds.
            let _ = self.method(index);
            self.wholes(first, first_said);
        }
        self.found
    }

    fn node(&mut self) -> Node {
        let node = LOCAL | self.found.size;
        self.found.size += 2;
        node
    }

    /// The node the instruction at `at` makes, `which` of them.
    fn made(&mut self, at: usize, which: u8) -> Node {
        if let Some(&node) = self.made.get(&(at, which)) {
            return node;
        }
        let node = self.node();
        self.made.insert((at, which), node);
        node
    }

    /// `to` can be what `from` is. What a function is given later is only an
    /// end that things go into, so nothing comes back from there.
    fn flow(&mut self, from: Node, to: Node) {
        self.leads(from, to, 0);
    }

    /// The same, where `how` says what of that comes back.
    fn leads(&mut self, from: Node, to: Node, how: Node) {
        if from != NOTHING && from != EMPTY && from != to {
            self.found.edges.push((from | how, to));
            if from & 1 == 0 {
                self.found.edges.push((to + 1, from + 1));
            }
        }
    }

    /// `value` is put into `holder`.
    fn put(&mut self, value: Node, holder: Node) {
        if value != NOTHING && value != EMPTY && holder != NOTHING {
            self.found.edges.push((value, holder | 1));
        }
    }

    fn meets(&mut self, value: Node, mut uses: Uses) {
        if value != NOTHING && value != EMPTY {
            if self.answers {
                uses = uses::as_answer(uses);
            }
            self.found.edges.extend(ends(uses).map(|end| (value, end)));
            if uses & uses::SHOWN != 0 {
                let site = (self.class.name, self.method);
                self.found.files.shown.push(site);
            }
        }
    }

    /// The node an instruction makes, and whether this is the first time.
    fn makes(&mut self, at: usize, which: u8) -> (Node, bool) {
        let is_new = !self.made.contains_key(&(at, which));
        (self.made(at, which), is_new)
    }

    /// What a text that is written right there says.
    fn said(&self, value: Node) -> Option<Cow<'a, str>> {
        const NEAR: usize = 64;
        let mut texts = self.found.texts.iter().rev().take(NEAR);
        let (_, text) = texts.find(|(node, _)| *node == value && value != NOTHING)?;
        Some(text.text.clone())
    }

    /// A value that others are put into and come out of again.
    fn holder(&mut self, at: usize) -> Node {
        let is_new = !self.made.contains_key(&(at, 0));
        let node = self.made(at, 0);
        if is_new {
            self.found.edges.push((node + 1, node));
        }
        node
    }

    /// One value that is any of `values`.
    fn join(&mut self, at: usize, which: u8, values: impl IntoIterator<Item = Node>) -> Node {
        let mut one = NOTHING;
        let mut joined = NOTHING;
        for value in values {
            if value == NOTHING || value == one {
                continue;
            }
            if one == NOTHING {
                one = value;
                continue;
            }
            if joined == NOTHING {
                joined = self.made(at, which);
                self.flow(one, joined);
            }
            self.flow(value, joined);
        }
        if joined == NOTHING { one } else { joined }
    }

    fn text(&mut self, at: usize, which: u8, text: Cow<'a, str>) -> Node {
        if let Some(&node) = self.made.get(&(at, which)) {
            return node;
        }
        let node = self.made(at, which);
        self.found.texts.push((
            node,
            Text {
                text,
                class: self.class.name,
                method: self.method,
                uses: 0,
                is_direct: false,
                whole: None,
                values: Vec::new(),
                id: None,
            },
        ));
        node
    }

    fn method(&mut self, index: usize) -> Option<()> {
        let method = &self.class.methods[index];
        let code = method.code.as_ref()?;
        let at = self.program.methods[&Member {
            owner: self.class.name,
            name: method.name,
            desc: method.desc,
        }];
        let (locals, stack) = (usize::from(code.locals), usize::from(code.stack));

        // Where instructions begin, and where blocks do.
        const INSTRUCTION: u8 = 1;
        const BLOCK: u8 = 2;
        let mut begins = vec![0_u8; code.bytes.len()];
        let mut place = 0;
        while place < code.bytes.len() {
            begins[place] |= INSTRUCTION;
            let (mut is_jump, mut fits) = (false, true);
            let goes_on = op::jumps(code.bytes, place, |to| {
                is_jump = true;
                match begins.get_mut(to) {
                    Some(begin) => *begin |= BLOCK,
                    None => fits = false,
                }
            })?;
            place += op::length(code.bytes, place)?;
            if !fits {
                return None;
            }
            if (is_jump || !goes_on) && place < code.bytes.len() {
                begins[place] |= BLOCK;
            }
        }
        *begins.first_mut()? |= BLOCK;
        for handler in &code.handlers {
            for place in [handler.start, handler.target] {
                *begins.get_mut(usize::from(place))? |= BLOCK;
            }
            if let Some(end) = begins.get_mut(usize::from(handler.end)) {
                *end |= BLOCK;
            }
        }
        let mut starts = Vec::new();
        let mut blocks = Blocks {
            code: code.bytes,
            locals,
            at: vec![NO_BLOCK; begins.len()],
            entries: Vec::new(),
            next: BTreeSet::from([0]),
        };
        for (place, begin) in begins.iter().enumerate() {
            if begin & BLOCK != 0 {
                if begin & INSTRUCTION == 0 {
                    return None;
                }
                blocks.at[place] = starts.len() as u32;
                starts.push(place);
            }
        }
        if starts.len().saturating_mul(locals + stack + 1) > MAX_SLOTS
            || starts.len().saturating_mul(code.handlers.len()) > MAX_SLOTS
        {
            return None;
        }
        blocks.entries.resize_with(starts.len(), || None);

        let mut slots = vec![NOTHING; locals];
        let mut local = usize::from(!at.is_static);
        for (index, argument) in arguments(method.desc).enumerate() {
            if is_reference(argument) {
                *slots.get_mut(local)? = at.parameter(index);
            }
            local += places(argument);
        }
        blocks.enter(self, 0, &slots);

        let mut rounds = MAX_ROUNDS * code.bytes.len();
        let mut targets = Vec::new();
        while let Some(block) = blocks.next.pop_first() {
            self.block = block;
            self.kinds.clear();
            let start = starts[block];
            slots.clone_from(&blocks.entries[block].as_ref()?.slots);
            let handlers: Vec<usize> = code
                .handlers
                .iter()
                .filter(|handler| (handler.start..handler.end).contains(&(start as u16)))
                .map(|handler| usize::from(handler.target))
                .collect();
            for &handler in &handlers {
                blocks.fail(self, handler, &slots);
            }
            let mut place = start;
            loop {
                rounds = rounds.checked_sub(1)?;
                let stored = self.step(&mut slots, &blocks, place, at)?;
                self.forget(slots.len());
                if slots.len() > locals + stack {
                    return None;
                }
                if stored {
                    for &handler in &handlers {
                        blocks.fail(self, handler, &slots);
                    }
                }
                targets.clear();
                let goes_on = op::jumps(code.bytes, place, |to| targets.push(to))?;
                place += op::length(code.bytes, place)?;
                for &target in &targets {
                    blocks.enter(self, target, &slots)?;
                }
                if !goes_on {
                    break;
                }
                if *blocks.at.get(place)? != NO_BLOCK {
                    blocks.enter(self, place, &slots)?;
                    break;
                }
            }
        }
        Some(())
    }

    /// Does what the instruction at `at` does. Whether it stored a value in a
    /// local variable.
    fn step(
        &mut self,
        slots: &mut Vec<Node>,
        blocks: &Blocks,
        at: usize,
        method: MethodAt,
    ) -> Option<bool> {
        let code = blocks.code;
        let locals = blocks.locals;
        let opcode = code[at];
        // How far down the stack goes in between: what is above is something new.
        let low = Cell::new(slots.len());
        let pop = |slots: &mut Vec<Node>| {
            if slots.len() <= locals {
                return None;
            }
            let value = slots.pop();
            low.set(low.get().min(slots.len()));
            value
        };
        let local = |slots: &mut Vec<Node>, index: usize| (index < locals).then(|| slots[index]);
        match opcode {
            op::LDC | op::LDC_W => {
                let index = match opcode {
                    op::LDC => u16::from(code[at + 1]),
                    _ => u16_at(code, at + 1)? as u16,
                };
                let node = match self.class.pool.text(index) {
                    Some(text) if !text.is_empty() => self.text(at, 0, text),
                    Some(_) => EMPTY,
                    None => self.class_value(at, self.class.pool.class(index)),
                };
                slots.push(node);
            }
            op::ALOAD | op::ALOAD_0..=op::ALOAD_3 => {
                let index = match opcode {
                    op::ALOAD => usize::from(code[at + 1]),
                    _ => usize::from(opcode - op::ALOAD_0),
                };
                let node = local(slots, index)?;
                slots.push(node);
            }
            op::ISTORE..=op::ASTORE | op::ISTORE_0..=op::ASTORE_3 => {
                let (kind, index) = match opcode {
                    op::ISTORE..=op::ASTORE => (opcode - op::ISTORE, usize::from(code[at + 1])),
                    _ => (
                        (opcode - op::ISTORE_0) / 4,
                        usize::from((opcode - op::ISTORE_0) % 4),
                    ),
                };
                return self.store(slots, locals, kind, index);
            }
            op::WIDE => {
                let index = u16_at(code, at + 2)?;
                match code[at + 1] {
                    op::ALOAD => {
                        let node = local(slots, index)?;
                        slots.push(node);
                    }
                    op::LLOAD | op::DLOAD => slots.extend([NOTHING; 2]),
                    op::ILOAD..=op::DLOAD => slots.push(NOTHING),
                    kind @ op::ISTORE..=op::ASTORE => {
                        return self.store(slots, locals, kind - op::ISTORE, index);
                    }
                    _ => {}
                }
            }
            op::AALOAD => {
                pop(slots)?;
            }
            op::AASTORE => {
                let kind = self.kind_at(slots.len());
                let value = pop(slots)?;
                pop(slots)?;
                let array = pop(slots)?;
                self.put(value, array);
                if let Some(values) = self.values.get_mut(&array)
                    && !values.iter().any(|&(place, _)| place == at)
                {
                    values.push((at, Put { node: value, kind }));
                }
                if let Some(lines) = self.arrays.get_mut(&(array, self.block))
                    && !lines.iter().any(|&(place, _)| place == at)
                {
                    lines.push((at, value));
                }
            }
            op::ANEWARRAY => {
                pop(slots)?;
                let node = self.holder(at);
                match self.class.pool.class(u16_at(code, at + 1)? as u16) {
                    "java/lang/String" => {
                        self.arrays.entry((node, self.block)).or_default();
                    }
                    "java/lang/Object" => {
                        self.values.entry(node).or_default();
                    }
                    _ => {}
                }
                slots.push(node);
            }
            op::MULTIANEWARRAY => {
                for _ in 0..code[at + 3] {
                    pop(slots)?;
                }
                let node = self.holder(at);
                slots.push(node);
            }
            op::DUP..=op::SWAP => {
                if opcode != op::DUP {
                    low.set(slots.len().saturating_sub(4));
                }
                shuffle(slots, locals, opcode)?;
            }
            op::ARETURN => {
                let value = pop(slots)?;
                self.flow(value, method.gives);
            }
            op::GETSTATIC..=op::PUTFIELD => {
                let field = self.class.pool.member(u16_at(code, at + 1)? as u16)?;
                let node = match self.program.field(field) {
                    _ if is_color(field.desc) => COLOR,
                    Some(node) if is_reference(field.desc) => node,
                    Some(_) => NOTHING,
                    None => match uses::field(field.owner, field.name) {
                        Some(uses) => {
                            let node = self.made(at, 0);
                            self.meets(node, uses);
                            self.meets(node + 1, uses);
                            node
                        }
                        None => match source::folder(field.owner, field.name) {
                            Some(folder) => self.folder(at, 0, folder),
                            None => NOTHING,
                        },
                    },
                };
                if matches!(opcode, op::PUTSTATIC | op::PUTFIELD) {
                    let value = (0..places(field.desc)).try_fold(NOTHING, |_, _| pop(slots))?;
                    if node != NOTHING {
                        self.flow(value, node);
                    }
                }
                if matches!(opcode, op::GETFIELD | op::PUTFIELD) {
                    pop(slots)?;
                }
                if matches!(opcode, op::GETSTATIC | op::GETFIELD) {
                    slots.push(node);
                    slots.extend((1..places(field.desc)).map(|_| NOTHING));
                }
            }
            op::NEW => {
                let class = self.class.pool.class(u16_at(code, at + 1)? as u16);
                let is_component =
                    matches!(uses::rule(class, "<init>", ""), Some(Rule::Component(_)));
                let node = if uses::holds(class) || is_component || class == "java/lang/String" {
                    self.holder(at)
                } else if source::is_made(class) {
                    self.made(at, 0)
                } else if self.is_type(class) {
                    self.class_value(at, class)
                } else {
                    self.function_object(at, class)
                };
                slots.push(node);
            }
            op::INVOKEVIRTUAL..=op::INVOKEINTERFACE => {
                let is_static = opcode == op::INVOKESTATIC;
                let call = self.call(u16_at(code, at + 1)? as u16, is_static)?;
                let mut values = Vec::with_capacity(call.arguments.len());
                for argument in call.arguments.iter().rev() {
                    let value = (0..places(argument.desc)).try_fold(NOTHING, |_, _| pop(slots))?;
                    values.push(if is_reference(argument.desc) {
                        value
                    } else {
                        NOTHING
                    });
                }
                values.reverse();
                let of = match opcode {
                    op::INVOKESTATIC => None,
                    _ => Some(pop(slots)?),
                };
                let given = self.calls(at, &call, of, &values);
                // `stack.getHoverName().copy()` is a name still.
                let kind = match of.is_some() && values::stays(call.member.name) {
                    true => self.kind_at(slots.len() + 1),
                    false => call.value.clone(),
                };
                self.forget(low.get());
                give(slots, call.gives, given);
                low.set(slots.len());
                if kind != LineValue::Unknown {
                    self.kinds.push((slots.len(), kind));
                }
            }
            op::INVOKEDYNAMIC => {
                let (link, name, desc) = self.class.pool.dynamic(u16_at(code, at + 1)? as u16)?;
                let mut puts = Vec::new();
                let types: Vec<&str> = arguments(desc).collect();
                for argument in types.iter().rev() {
                    let kind = match is_color(argument) {
                        true => LineValue::Style,
                        false => {
                            let of_type = values::of(argument);
                            of_type.unwrap_or_else(|| self.kind_at(slots.len()))
                        }
                    };
                    let is_text = is_component(argument) || *argument == "Ljava/lang/String;";
                    let kind = match kind {
                        LineValue::Unknown if is_text => LineValue::Text,
                        kind => kind,
                    };
                    let value = (0..places(argument)).try_fold(NOTHING, |_, _| pop(slots))?;
                    let node = if is_reference(argument) {
                        value
                    } else {
                        NOTHING
                    };
                    puts.push(Put { node, kind });
                }
                puts.reverse();
                let given = self.linked(at, link, name, desc, puts);
                give(slots, gives(desc), given);
            }
            _ => {
                let (takes, leaves) = op::effect(opcode);
                for _ in 0..takes {
                    pop(slots)?;
                }
                slots.extend(std::iter::repeat_n(NOTHING, leaves));
            }
        }
        self.forget(low.get());
        Some(false)
    }

    /// What a call gave that ends at this height of the stack.
    fn kind_at(&self, height: usize) -> LineValue {
        let mut kinds = self.kinds.iter().rev();
        let kind = kinds.find(|(at, _)| *at == height);
        kind.map_or(LineValue::Unknown, |(_, kind)| kind.clone())
    }

    /// The stack was only this high: what was above it is gone.
    fn forget(&mut self, height: usize) {
        while self.kinds.last().is_some_and(|(at, _)| *at > height) {
            self.kinds.pop();
        }
    }

    /// Stores what is on the stack in a local variable. `kind` is the type:
    /// int, long, float, double, reference.
    fn store(
        &mut self,
        slots: &mut Vec<Node>,
        locals: usize,
        kind: u8,
        index: usize,
    ) -> Option<bool> {
        let takes = if matches!(kind, 1 | 3) { 2 } else { 1 };
        if slots.len() < locals + takes || index + takes > locals {
            return None;
        }
        let value = slots[slots.len() - takes];
        slots.truncate(slots.len() - takes);
        slots[index] = value;
        slots[index + takes - 1] = value;
        Some(value != NOTHING)
    }

    /// A class that is a value itself, as `Reward.class`.
    fn class_value(&mut self, at: usize, class: &'a str) -> Node {
        if class.is_empty() {
            return NOTHING;
        }
        let (node, is_new) = self.makes(at, 0);
        if is_new {
            self.found.files.classes.push((node, class));
        }
        node
    }

    /// Whether objects of this class say a type: `new TypeToken<…>() {}`.
    fn is_type(&self, class: &str) -> bool {
        let class = self.program.by_name.get(class);
        class.is_some_and(|class| class.superclass.ends_with("/TypeToken"))
    }

    fn folder(&mut self, at: usize, which: u8, folder: &'static str) -> Node {
        let (node, is_new) = self.makes(at, which);
        if is_new {
            self.found.files.folders.push((node, folder));
        }
        node
    }

    fn call(&mut self, index: u16, is_static: bool) -> Option<Rc<Call<'a>>> {
        if let Some(call) = self.calls.get(&index) {
            return Some(Rc::clone(call));
        }
        let member = self.class.pool.member(index)?;
        let call = Rc::new(self.describe(member, is_static));
        self.calls.insert(index, Rc::clone(&call));
        Some(call)
    }

    fn describe(&self, member: Member<'a>, is_static: bool) -> Call<'a> {
        let Member { owner, name, desc } = member;
        // The array has all methods of Object, and gives itself when copied.
        let owner = if owner.starts_with('[') {
            "java/lang/Object"
        } else {
            owner
        };
        // What gets and gives only numbers neither reads a file nor shows a text.
        let is_about_things = desc.contains(['L', '[']);
        let mut place = match is_about_things {
            true => uses::place(owner, name),
            false => uses::ELSEWHERE,
        };
        let does = if self.is_debug && owner.ends_with("/CallbackInfoReturnable") {
            // What a mixin adds to the lines of F3.
            Does::Known(match name {
                "getReturnValue" => Rule::Lines(uses::DEBUG),
                _ => Rule::Uses(&[uses::DEBUG]),
            })
        } else if let Some(rule) = uses::rule(owner, name, desc) {
            Does::Known(rule)
        } else if name == "<init>" && self.program.scripts.contains(owner) {
            Does::Known(Rule::Uses(&[uses::READ]))
        } else if let Some(at) = self.program.method(member) {
            Does::Own(at)
        } else {
            let mut outside = Vec::new();
            if self.program.by_name.contains_key(owner) {
                self.program.ancestors(owner, |name| outside.push(name));
                let mut places = outside.iter().map(|owner| uses::place(owner, name));
                place = places
                    .find(|&place| place != uses::ELSEWHERE)
                    .unwrap_or(place);
            }
            let mut rules = outside
                .iter()
                .filter_map(|owner| uses::rule(owner, name, desc));
            let rule = rules.next().or_else(|| uses::guess(name));
            rule.map_or(Does::Unknown, Does::Known)
        };
        let types: Vec<&str> = arguments(desc).collect();
        let source = is_about_things
            .then(|| source::source(owner, name, &types, gives(desc), is_static))
            .flatten();
        // A mod's own is gone through like all its code, except for those that
        // give any value anybody asks for: `getString(json, "title")`.
        let source = source.filter(|source| match source {
            Source::Named { .. } => !matches!(does, Does::Own(_)) || is_static,
            Source::Folder(_) | Source::Entry { .. } => true,
            _ => !matches!(does, Does::Own(_)),
        });
        let is_group = !matches!(does, Does::Known(ref rule) if *rule != Rule::Put)
            && types
                .iter()
                .filter(|desc| is_text(desc) || is_component(desc))
                .count()
                > 1;
        let asks_for_line = matches!(
            does,
            Does::Known(Rule::Component(&[uses::KEY, ..]) | Rule::Uses(&[uses::KEY, ..]))
        );
        let at = |desc| types.iter().position(|argument| *argument == desc);
        let line = at("Ljava/lang/String;").zip(at("[Ljava/lang/Object;"));
        Call {
            member,
            source,
            value: values::given(owner, name, desc),
            line: line.filter(|_| asks_for_line),
            is_group,
            is_setting: is_group
                && types.first() == Some(&"Ljava/lang/String;")
                && source::is_about_settings(owner),
            arguments: arguments(desc)
                .map(|desc| Argument {
                    desc,
                    is_text: is_text(desc),
                    is_component: is_component(desc),
                })
                .collect(),
            special: Special::of(owner, name),
            gives: gives(desc),
            has: match does {
                Does::Own(_) if !is_static && is_text(gives(desc)) && types.is_empty() => {
                    self.program.has(member)
                }
                _ => None,
            },
            does,
            place,
        }
    }

    /// What `call` does with `values` and what it is called `of`; what comes
    /// back.
    fn calls(&mut self, at: usize, call: &Call<'a>, of: Option<Node>, values: &[Node]) -> Node {
        if call.special == Some(Special::ScalaReturn)
            && let Some(&returned) = self.program.returned.get(super::outermost(self.class.name))
        {
            return match (call.member.name, values) {
                ("<init>", &[_, value]) => {
                    self.flow(value, returned);
                    NOTHING
                }
                ("value", _) => returned,
                _ => NOTHING,
            };
        }
        if let Some((key, array)) = call.line
            && let Some(key) = self.said(values[key])
            && let Some(puts) = self.array_of(values[array])
        {
            self.lines.push((key, puts));
        }
        if call.is_setting {
            let mut written = values.iter().filter_map(|&at| Some((at, self.said(at)?)));
            if let (Some((_, name)), Some((text, _))) = (written.next(), written.next())
                && shape::is_id(&name)
            {
                let setting = (name, text, self.class.name, self.method);
                self.found.files.settings.push(setting);
            }
        }
        if call.is_group {
            let before = self.groups.len();
            let group = values.iter().filter(|&&value| value & LOCAL != 0);
            self.groups.extend(group);
            match self.groups.len() - before {
                0 | 1 => self.groups.truncate(before),
                _ => self.groups.push(NOTHING),
            }
        }
        let given = self.does(at, call, of, values);
        match call.special {
            Some(Special::Keeps { is_kept }) => {
                if let Some(&kind) = values.first()
                    && kind != NOTHING
                {
                    if is_kept && let Some(&value) = values.get(1) {
                        self.put(value, kind);
                    }
                    return kind;
                }
            }
            Some(Special::Loader) => self.loads_data(call, values),
            Some(Special::Built) if given != NOTHING => {
                self.builders.insert(given);
            }
            Some(Special::OwnClass) => {
                let (node, is_new) = self.makes(at, 0);
                if is_new {
                    self.found.files.heirs.push((node, self.class.name));
                }
                return node;
            }
            _ => {}
        }
        match call.source {
            Some(source) => self.reads(at, call, source, of, values, given),
            None => given,
        }
    }

    /// What was put into an array of values, in its order.
    fn array_of(&self, array: Node) -> Option<Vec<Put>> {
        let mut puts = self.values.get(&array)?.clone();
        puts.sort_by_key(|&(at, _)| at);
        Some(puts.into_iter().map(|(_, put)| put).collect())
    }

    /// The files a loader made from the game's gets: `super(GSON, "rewards")`.
    fn loads_data(&mut self, call: &Call<'a>, values: &[Node]) {
        let mut names = call.arguments.iter().zip(values);
        let folder = names.find(|(argument, _)| argument.desc == "Ljava/lang/String;");
        let Some((_, &folder)) = folder else {
            return;
        };
        for method in &self.class.methods {
            if source::gets_data(method.name) {
                let at = self.program.methods[&Member {
                    owner: self.class.name,
                    name: method.name,
                    desc: method.desc,
                }];
                let made = (at.parameter(0), Made::Data, vec![folder]);
                self.found.files.made.push(made);
            }
        }
    }

    /// What a call does with a file or a document. `given` is what it gives
    /// besides, `NOTHING` for one outside the jar.
    fn reads(
        &mut self,
        at: usize,
        call: &Call<'a>,
        source: Source,
        of: Option<Node>,
        values: &[Node],
        given: Node,
    ) -> Node {
        const SOURCE: u8 = u8::MAX;
        let is_new = call.member.name == "<init>";
        let all: Vec<Node> = of.into_iter().chain(values.iter().copied()).collect();
        let value = |index: usize| all.get(index).copied().unwrap_or(NOTHING);
        let (class, method) = (self.class.name, self.method);
        match source {
            Source::Same { of, is_text: false } => match value(of) {
                NOTHING => given,
                same => same,
            },
            Source::Each { of } => {
                let (node, is_new) = self.makes(at, SOURCE);
                if is_new {
                    self.found.files.named.push(Named {
                        node,
                        of: value(of),
                        key: NOTHING,
                        by: NOTHING,
                        is_of_worlds: source::is_of_worlds(call.member.owner),
                        name: Some(Cow::Borrowed(EACH)),
                        is_text: false,
                        class,
                        method,
                    });
                }
                self.flow(given, node);
                node
            }
            Source::Same { of, is_text } | Source::Named { of, is_text, .. } => {
                let (node, is_new) = self.makes(at, SOURCE);
                if is_new {
                    let key = match source {
                        Source::Named { key, .. } => value(key),
                        _ => NOTHING,
                    };
                    let name = self.said(key);
                    self.found.files.named.push(Named {
                        node,
                        of: value(of),
                        key: if name.is_some() { NOTHING } else { key },
                        by: match (source, &call.does) {
                            // `Json.text(json, "title")`: what comes of it shows there.
                            (Source::Named { key, .. }, Does::Own(method))
                                if all.len() == values.len() =>
                            {
                                method.parameter(key)
                            }
                            _ => NOTHING,
                        },
                        is_of_worlds: source::is_of_worlds(call.member.owner),
                        name,
                        is_text,
                        class,
                        method,
                    });
                }
                self.flow(given, node);
                if call.member.name == "<init>" {
                    self.flow(node, value(0));
                }
                // The code may have put the document together itself:
                // `parse("{\"title\": \"" + title + "\"}").get("title")`.
                let document = value(of);
                let documents = self.chosen.get(&document);
                let documents = documents.map_or(vec![document], Vec::clone);
                for document in documents {
                    if let Some(&content) = self.contents.get(&document) {
                        self.flow(content, node);
                    }
                }
                let mut types = call.arguments.iter().zip(values);
                if types.any(|(argument, &value)| {
                    argument.desc == "Ljava/lang/Class;" && self.is_component_class(value)
                }) {
                    self.meets(node, uses::WRITTEN);
                }
                // What it gives when there is nothing by that name.
                if let Source::Named { key, .. } = source
                    && !matches!(call.does, Does::Own(_))
                {
                    let first = usize::from(all.len() > values.len());
                    let behind = call.arguments.iter().zip(first..).zip(values);
                    let default = behind.filter(|((argument, at), _)| {
                        *at > key && argument.desc == "Ljava/lang/String;" && is_text
                    });
                    if let Some((_, &default)) = default.last()
                        && !call.member.owner.ends_with("/Configuration")
                    {
                        self.flow(default, node);
                    }
                }
                node
            }
            Source::Made(made) => {
                let (node, is_first) = match is_new {
                    true => (value(0), true),
                    false => self.makes(at, SOURCE),
                };
                if node == NOTHING || !is_first {
                    return node;
                }
                let parts = usize::from(is_new);
                let made = match made {
                    Made::Of(index) => Made::Of(index - parts),
                    Made::Parsed(index) => Made::Parsed(index - parts),
                    Made::Content(index) => {
                        self.contents.insert(node, value(index));
                        self.meets(value(index), uses::DOCUMENT);
                        Made::Content(index - parts)
                    }
                    made => made,
                };
                let mut of = Vec::new();
                for (index, &part) in all.iter().enumerate().skip(parts) {
                    // `Path.of("config", "a", "b")`
                    match self.arrays.get(&(part, self.block)) {
                        Some(lines) if made == Made::Path => {
                            of.extend(lines.iter().map(|&(_, line)| line));
                        }
                        _ if made == Made::Path && self.is_empty_list(call, &all, index) => {}
                        _ => of.push(part),
                    }
                }
                if matches!(made, Made::Parsed(_) | Made::Content(_))
                    && source::is_of_worlds(class_of(call.gives))
                {
                    self.found.files.of_worlds.push(node);
                }
                self.found.files.made.push((node, made, of));
                node
            }
            Source::Folder(folder) => self.folder(at, SOURCE, folder),
            Source::Filled { of, like } => {
                let (node, is_new) = self.makes(at, SOURCE);
                if is_new {
                    self.found.files.filled.push(Filled {
                        node,
                        of: value(of),
                        like: value(like),
                        class,
                        method,
                    });
                    let first = all.len() - values.len();
                    let argument = call.arguments.get(of - first);
                    let is_text = argument.is_some_and(|a| a.desc == "Ljava/lang/String;");
                    let made = match is_text {
                        true => Made::Content(0),
                        false => Made::Parsed(0),
                    };
                    self.found.files.made.push((node, made, vec![value(of)]));
                    if is_text {
                        self.contents.insert(node, value(of));
                        self.meets(value(of), uses::DOCUMENT);
                    }
                    if self.is_component_class(value(like)) {
                        self.meets(value(of), uses::WRITTEN);
                    }
                }
                self.flow(given, node);
                node
            }
            Source::Entry { key } => {
                let (node, is_new) = self.makes(at, SOURCE);
                if is_new && let Some(name) = self.said(value(key)) {
                    self.entries.insert(node, name);
                }
                node
            }
            Source::Getter { of, by } => {
                if let Some(name) = self.entries.get(&value(of)) {
                    let getter = (name.clone(), value(by), class, method);
                    self.found.files.getters.push(getter);
                }
                given
            }
            Source::Loaded { of } => {
                if value(0) != NOTHING {
                    let made = (value(0), Made::Parsed(0), vec![value(of)]);
                    self.found.files.made.push(made);
                }
                given
            }
            Source::Setting { key } => {
                let folder = self.folder(at, SOURCE - 1, "config/\u{2}*.toml");
                let (node, is_new) = self.makes(at, SOURCE);
                if is_new {
                    let name = self.said(value(key));
                    self.found.files.named.push(Named {
                        node,
                        of: folder,
                        key: NOTHING,
                        by: NOTHING,
                        is_of_worlds: false,
                        name,
                        is_text: false,
                        class,
                        method,
                    });
                }
                node
            }
        }
    }

    /// Whether a value is `Component.class`.
    fn is_component_class(&self, value: Node) -> bool {
        const NEAR: usize = 64;
        let mut classes = self.found.files.classes.iter().rev().take(NEAR);
        let class = classes.find(|(node, _)| *node == value && value != NOTHING);
        class.is_some_and(|(_, class)| is_component(&format!("L{class};")))
    }

    /// Whether a value is the array of a call that is given nothing more:
    /// `Path.of("config")`.
    fn is_empty_list(&self, call: &Call<'a>, all: &[Node], index: usize) -> bool {
        let first = all.len() - call.arguments.len();
        let argument = index.checked_sub(first).map(|at| &call.arguments[at]);
        argument.is_some_and(|argument| argument.desc.starts_with('['))
    }

    /// What `call` does with `values` as texts; what comes back.
    fn does(&mut self, at: usize, call: &Call<'a>, of: Option<Node>, values: &[Node]) -> Node {
        let rule = match call.does {
            Does::Own(method) => {
                let answer = if self.answers { ANSWER } else { 0 };
                for (index, &value) in values.iter().enumerate() {
                    self.leads(value, method.parameter(index), answer);
                }
                let Some(has) = call.has else {
                    return method.gives;
                };
                let (node, is_new) = self.makes(at, 0);
                if is_new {
                    self.found.edges.push((method.gives | KIND, node));
                    self.found.files.kinds.push(Kind {
                        gives: method.gives,
                        given: node,
                        of: has,
                        kind: call.member.owner,
                    });
                }
                return node;
            }
            Does::Unknown => {
                if values.iter().any(|&value| value != NOTHING) {
                    let node = self.made(at, 0);
                    self.found.lost.push(node);
                    let is_component = is_component(call.gives);
                    for &value in values {
                        self.flow(value, node);
                        // Another mod makes it into something for the screen.
                        if is_component {
                            self.meets(value, uses::WRITTEN);
                        }
                    }
                    self.stands(call, values);
                }
                return NOTHING;
            }
            Does::Known(rule) => rule,
        };
        let is_new = call.member.name == "<init>";
        // What a static method is called on is what it gets first.
        let (this, rest, types) = match of {
            Some(this) => (this, values, &call.arguments[..]),
            None if values.is_empty() => (NOTHING, values, &call.arguments[..]),
            None => (values[0], &values[1..], &call.arguments[1..]),
        };
        match rule {
            Rule::Uses(uses) => {
                self.used(&call.arguments, values, uses);
                if uses.iter().any(|uses| uses & uses::SHOWN != 0) {
                    self.stands(call, values);
                }
                if source::stores(call.member.owner, call.member.name) {
                    let texts = values.iter().filter(|&&value| value != NOTHING);
                    self.found.files.stored.extend(texts);
                    if let &[name, value, ..] = values
                        && let Some(name) = self.said(name)
                    {
                        self.found.files.kept.push((name, value));
                    }
                }
                if let (Some(uses), Some(&first)) = (uses.first(), values.first())
                    && uses & uses::WRITTEN != 0
                    && call
                        .arguments
                        .first()
                        .is_some_and(|argument| !argument.is_text)
                {
                    self.meets(first, uses::WRITTEN);
                }
                NOTHING
            }
            Rule::Component(uses) => {
                self.used(&call.arguments, values, uses);
                let node = if is_new { this } else { self.made(at, 0) };
                let said = call
                    .arguments
                    .iter()
                    .zip(values)
                    .filter(|(argument, _)| argument.is_text);
                let mut text = NOTHING;
                // The text comes after the key it is there for.
                let first = usize::from(uses.first() == Some(&uses::READ));
                for (index, (_, &value)) in said.enumerate() {
                    if index == first {
                        text = value;
                    }
                    if value != NOTHING && node != NOTHING {
                        self.found.said.push((value, node));
                    }
                }
                self.part(node, at, text);
                node
            }
            Rule::Append => {
                for (argument, &value) in types.iter().zip(rest) {
                    if argument.is_text {
                        self.meets(value, uses::SHOWN);
                    }
                    if value != NOTHING && this != NOTHING {
                        self.found.said.push((value, this));
                    }
                    self.part(this, at, value);
                }
                this
            }
            Rule::Itself => this,
            Rule::Into => {
                if call.member.name.starts_with("add") {
                    self.lists.insert(this);
                }
                let is_text = call.member.owner.starts_with("java/lang/StringBu");
                for (&value, argument) in rest.iter().zip(types) {
                    match is_text && this != NOTHING {
                        true => self.appended.push((value, this)),
                        false => self.put(value, this),
                    }
                    self.part(
                        this,
                        at,
                        if is_reference(argument.desc) {
                            value
                        } else {
                            NOTHING
                        },
                    );
                }
                this
            }
            Rule::Put => {
                if let [keys @ .., value] = rest {
                    for &key in keys {
                        self.meets(key, uses::READ);
                        self.put(key, this);
                    }
                    self.put(*value, this);
                }
                this
            }
            Rule::Through => self.through(at, call, this, rest, types),
            Rule::Format => {
                let frame = match of {
                    Some(this) => this,
                    None => {
                        let mut texts = call
                            .arguments
                            .iter()
                            .zip(values)
                            .filter(|(argument, _)| argument.is_text);
                        texts.next().map_or(NOTHING, |(_, &value)| value)
                    }
                };
                self.meets(frame, uses::FORMAT);
                let mut types = call.arguments.iter();
                let array = types.position(|argument| argument.desc == "[Ljava/lang/Object;");
                if let Some(puts) = array.and_then(|array| self.array_of(values[array])) {
                    self.puts.push((frame, puts));
                }
                let (node, is_new) = self.makes(at, 0);
                // Of the name of a file only the frame says something.
                if is_new && self.said(frame).is_some_and(|frame| names_file(&frame)) {
                    let made = (node, Made::Of(0), vec![frame]);
                    self.found.files.made.push(made);
                }
                for &value in values.iter().chain(&of) {
                    self.flow(value, node);
                }
                node
            }
            Rule::Replace => {
                if let [sought, by @ ..] = rest {
                    self.meets(*sought, uses::COMPARED);
                    return self.join(at, 0, by.iter().copied().chain([this]));
                }
                this
            }
            Rule::Asks => {
                for &value in rest {
                    self.meets(value, uses::COMPARED);
                }
                NOTHING
            }
            Rule::Equals => {
                for &value in values.iter().chain(&of) {
                    self.meets(value, uses::COMPARED);
                }
                NOTHING
            }
            Rule::Runs => {
                for &value in rest {
                    self.put(value, this);
                }
                this
            }
            Rule::Lines(uses) => {
                let node = self.made(at, 0);
                self.meets(node + 1, uses);
                node
            }
            Rule::Cut(uses) => {
                let mut texts = 0;
                for (argument, &value) in call.arguments.iter().zip(values) {
                    if argument.desc == "[Ljava/lang/String;" {
                        self.lines(at, value, call.place);
                    } else if argument.is_text {
                        self.meets(value, *uses.get(texts).unwrap_or(&uses[uses.len() - 1]));
                        texts += 1;
                    }
                }
                self.stands(call, values);
                NOTHING
            }
        }
    }

    /// The texts and components among `values` stand where `call` puts them.
    fn stands(&mut self, call: &Call<'a>, values: &[Node]) {
        for (argument, &value) in call.arguments.iter().zip(values) {
            if argument.is_text || argument.is_component {
                self.meets(value, call.place);
            }
        }
    }

    /// An array is shown as one text in lines. Those that are written one
    /// behind the other are one row; a line that is made while the mod runs is
    /// one by itself.
    fn lines(&mut self, at: usize, array: Node, place: Uses) {
        let Some(lines) = self.arrays.get(&(array, self.block)).cloned() else {
            // Made elsewhere, where nobody knows how it is shown.
            self.meets(array, uses::SHOWN);
            return;
        };
        let written: Vec<Option<usize>> = lines
            .iter()
            .map(|&(_, line)| self.found.texts.iter().rposition(|&(node, _)| node == line))
            .collect();
        let said: Vec<Cow<'a, str>> = written
            .iter()
            .map(|text| text.map_or("\u{1}".into(), |text| self.found.texts[text].1.text.clone()))
            .collect();
        let whole = (lines.len() > 1).then(|| said.join("\n"));
        let mut from = 0;
        while from < lines.len() {
            let behind = said[from..].iter();
            let written_so = behind.take_while(|line| !line.contains('\u{1}')).count();
            let text = if written_so > 1 {
                let row = said[from..from + written_so].join("\n");
                let node = self.text(at, (from as u8).wrapping_add(1), row.into());
                self.meets(node, uses::SHOWN | place);
                self.found
                    .texts
                    .iter()
                    .rposition(|&(known, _)| known == node)
            } else {
                self.meets(lines[from].1, uses::SHOWN);
                written[from]
            };
            if let Some(text) = text {
                let text = &mut self.found.texts[text].1;
                if text.whole.is_none() && whole.as_deref() != Some(&*text.text) {
                    text.whole.clone_from(&whole);
                }
            }
            from += written_so.max(1);
        }
    }

    fn used(&mut self, arguments: &[Argument], values: &[Node], uses: &[Uses]) {
        let mut texts = 0;
        for (argument, &value) in arguments.iter().zip(values) {
            if !argument.is_text {
                continue;
            }
            if let Some(&uses) = uses.get(texts).or(uses.last()) {
                self.meets(value, uses);
            }
            texts += 1;
        }
    }

    /// Everything comes out again; a function gets the rest and what it makes
    /// of that comes out too.
    fn through(
        &mut self,
        at: usize,
        call: &Call<'a>,
        this: Node,
        rest: &[Node],
        types: &[Argument],
    ) -> Node {
        let mut out = Vec::with_capacity(rest.len() + 1);
        let mut functions = Vec::new();
        for (&value, argument) in rest.iter().zip(types) {
            if is_function(argument.desc) {
                functions.push(value);
            } else {
                out.push(value);
            }
        }
        out.push(this);
        for &function in &functions {
            for &value in &out {
                self.put(value, function);
            }
        }
        let is_mapped = [
            "map",
            "flatMap",
            "transform",
            "thenApply",
            "let",
            "also",
            "run",
        ]
        .iter()
        .any(|start| call.member.name.starts_with(start));
        if is_mapped && !functions.is_empty() {
            out.clear();
        }
        out.extend(functions);
        self.join(at, 0, out)
    }

    /// A call that is linked at run time: a joined text or a function.
    fn linked(
        &mut self,
        at: usize,
        link: u16,
        name: &'a str,
        desc: &'a str,
        puts: Vec<Put>,
    ) -> Node {
        let values: Vec<Node> = puts.iter().map(|put| put.node).collect();
        let values = values.as_slice();
        let class = self.class;
        let Some(link) = class.links.get(usize::from(link)) else {
            return NOTHING;
        };
        let Some((by, _)) = class.pool.handle(link.method) else {
            return NOTHING;
        };
        match (by.owner, by.name) {
            ("java/lang/invoke/StringConcatFactory", "makeConcatWithConstants") => {
                let recipe = link.arg(0).and_then(|recipe| class.pool.text(recipe));
                let Some(recipe) = recipe else {
                    return NOTHING;
                };
                // `\2` stands for a constant given beside the recipe, which
                // only a text with one of these two characters in it needs.
                let is_new = !self.made.contains_key(&(at, 0));
                let is_bare = recipe.chars().all(|c| c == '\u{1}');
                let node = if is_bare || recipe.contains('\u{2}') {
                    self.made(at, 0)
                } else {
                    self.text(at, 0, recipe.clone())
                };
                if is_new && recipe.contains('\u{1}') && (is_bare || names_file(&recipe)) {
                    let made = (node, Made::Joined, values.to_vec());
                    self.found.files.made.push(made);
                }
                let is_name = is_name(&recipe);
                for &value in values {
                    // `"quest." + id + ".title"`: nobody sees the ID.
                    match is_name {
                        true => self.meets(value, uses::READ),
                        false => self.flow(value, node),
                    }
                }
                self.sentences(at, node, &recipe, desc, values);
                if is_new && !is_bare {
                    self.puts.push((node, puts));
                }
                for (which, value) in (1..).zip(uses::values(class.name, &recipe)) {
                    let text = self.text(at, which, recipe.replace('\u{1}', value).into());
                    self.flow(text, node);
                }
                node
            }
            ("java/lang/invoke/StringConcatFactory", _) => self.join(at, 0, values.iter().copied()),
            ("java/lang/invoke/LambdaMetafactory", _) => {
                let Some((does, of_object)) =
                    link.arg(1).and_then(|handle| class.pool.handle(handle))
                else {
                    return NOTHING;
                };
                self.function(at, name, desc, does, of_object, values, link.arg(0))
            }
            _ => NOTHING,
        }
    }

    /// A new object of a class in the jar that is a function for somebody else,
    /// as Java wrote them before 8, and Scala and Kotlin long after.
    fn function_object(&mut self, at: usize, class: &'a str) -> Node {
        let Some(class) = self.program.by_name.get(class) else {
            return NOTHING;
        };
        let is_one = uses::is_function(class.superclass)
            || class
                .interfaces
                .iter()
                .any(|above| uses::is_function(above));
        if !is_one {
            return NOTHING;
        }
        let (node, is_new) = self.makes(at, 0);
        if is_new {
            for method in &class.methods {
                if method.access & ACC_STATIC != 0 || !uses::is_run(method.name) {
                    continue;
                }
                let run = self.program.methods[&Member {
                    owner: class.name,
                    name: method.name,
                    desc: method.desc,
                }];
                for index in 0..arguments(method.desc).count() {
                    self.found.edges.push((node + 1, run.parameter(index)));
                }
                self.flow(run.gives, node);
            }
        }
        node
    }

    /// A lambda or a method somebody is given to call. What it has with it
    /// goes in first, then what it is called with.
    #[allow(clippy::too_many_arguments)]
    fn function(
        &mut self,
        at: usize,
        name: &'a str,
        desc: &'a str,
        does: Member<'a>,
        of_object: bool,
        with: &[Node],
        called: Option<u16>,
    ) -> Node {
        let node = self.made(at, 0);
        let call = self.describe(does, !of_object);
        let parameters = call.arguments.len();
        // Called through an interface of the jar, which has nodes of its own.
        let interface = Member {
            owner: class_of(gives(desc)),
            name,
            desc: called.map_or("", |at| self.class.pool.method_type(at)),
        };
        let declared = self.program.methods.get(&interface).copied();
        let Does::Own(method) = call.does else {
            // Somebody else's: with it goes what is given to it later.
            let mut with = with.iter().copied();
            let mut later = 0;
            let mut next = || {
                with.next().unwrap_or_else(|| {
                    later += 1;
                    declared.map_or(node + 1, |declared| declared.parameter(later - 1))
                })
            };
            let of = of_object.then(&mut next);
            let arguments: Vec<Node> = (0..parameters).map(|_| next()).collect();
            let given = match call.does {
                Does::Known(_) => self.calls(at, &call, of, &arguments),
                _ if call.source.is_some() => self.calls(at, &call, of, &arguments),
                _ => NOTHING,
            };
            self.flow(given, node);
            if let Some(declared) = declared {
                self.flow(given, declared.gives);
            }
            return node;
        };
        // An object it is called on is not a parameter.
        let with = if of_object && !with.is_empty() {
            &with[1..]
        } else {
            with
        };
        for (index, &value) in with.iter().enumerate().take(parameters) {
            self.flow(value, method.parameter(index));
        }
        for index in with.len()..parameters {
            self.found.edges.push((node + 1, method.parameter(index)));
        }
        self.flow(method.gives, node);
        if let Some(declared) = declared {
            for index in with.len()..parameters {
                self.flow(
                    declared.parameter(index - with.len()),
                    method.parameter(index),
                );
            }
            self.flow(method.gives, declared.gives);
        }
        node
    }

    /// The sentences in a joined text without a word of its own, for which the
    /// code chooses one: `(open ? "Greater than " : "From ") + least`. Where the
    /// value goes in another language only the whole says. The game mod looks
    /// for it when the mod joins the text, and takes the pieces if it isn't
    /// there.
    fn sentences(&mut self, at: usize, node: Node, recipe: &str, desc: &str, values: &[Node]) {
        if shape::has_word(recipe) || is_name(recipe) || recipe.contains('\u{2}') {
            return;
        }
        let mut sentences = vec![String::new()];
        let mut chosen = Vec::new();
        let mut parts = 0;
        let mut values = values.iter().zip(arguments(desc));
        for c in recipe.chars() {
            let mut texts = Vec::new();
            if c == '\u{1}' {
                let Some((&value, desc)) = values.next() else {
                    return;
                };
                texts = self.choices(value);
                let is_color = value == COLOR || is_color(desc);
                parts += usize::from(!texts.is_empty() || !is_color);
            }
            if texts.is_empty() {
                sentences.iter_mut().for_each(|sentence| sentence.push(c));
                continue;
            }
            if sentences.len() * texts.len() > MAX_SENTENCES {
                return;
            }
            sentences = sentences
                .iter()
                .flat_map(|sentence| texts.iter().map(move |text| (sentence, text)))
                .map(|(sentence, &text)| format!("{sentence}{}", self.found.texts[text].1.text))
                .collect();
            chosen.extend(texts);
        }
        // Alone behind a colour it is all there is to say.
        if chosen.is_empty() || parts < 2 {
            return;
        }
        for piece in chosen {
            let piece = &mut self.found.texts[piece].1;
            if piece.whole.is_none() {
                piece.whole = sentences
                    .iter()
                    .find(|sentence| sentence.contains(&*piece.text))
                    .cloned();
            }
        }
        for (which, sentence) in (1..).zip(sentences) {
            let text = self.text(at, which, sentence.into());
            self.flow(text, node);
        }
    }

    /// The texts of which the code chooses this one, by their places in
    /// `found`; none when it can be something else too.
    fn choices(&self, value: Node) -> Vec<usize> {
        let mut texts = Vec::new();
        let mut nodes = vec![value];
        let mut next = 0;
        while let Some(&node) = nodes.get(next) {
            next += 1;
            if node == EMPTY {
                continue;
            }
            if let Some(chosen) = self.chosen.get(&node) {
                for node in chosen {
                    if !nodes.contains(node) {
                        nodes.push(*node);
                    }
                }
                continue;
            }
            let text = self
                .found
                .texts
                .iter()
                .rposition(|&(known, _)| known == node);
            match text {
                Some(text) if !self.found.texts[text].1.text.contains('\u{1}') => texts.push(text),
                _ => return Vec::new(),
            }
        }
        texts
    }

    /// `node` can be `value`.
    fn choose(&mut self, node: Node, value: Node) {
        let chosen = self.chosen.entry(node).or_default();
        if !chosen.contains(&value) {
            chosen.push(value);
        }
    }

    /// Remembers what was added to a builder or a component, for the whole it
    /// makes.
    fn part(&mut self, whole: Node, at: usize, value: Node) {
        if whole != NOTHING {
            let parts = self.parts.entry((whole, self.block)).or_default();
            if !parts.iter().any(|&(place, _)| place == at) {
                parts.push((at, value));
            }
        }
    }

    /// Puts the pieces into the texts they are built into. Of `"quest." + id +
    /// ".title"` nobody sees the ID.
    fn append(&mut self, index: &HashMap<Node, usize>) {
        let appended = std::mem::take(&mut self.appended);
        if appended.is_empty() {
            return;
        }
        // A part of a longer name: `item.`, `/icon.png`.
        let is_part = |text: &str| {
            text.contains(['.', ':', '/'])
                && text.contains(|c: char| c.is_ascii_lowercase())
                && is_name(text)
        };
        let of = |at: usize| self.found.texts[at].1.text.as_ref();
        // Whether all that is written of a text looks like a name, and whether
        // any of it is such a part.
        let mut names: HashMap<Node, (bool, bool)> = HashMap::default();
        if index.values().any(|&at| is_part(of(at))) {
            for (&(whole, _), parts) in &self.parts {
                let name = names.entry(whole).or_insert((true, false));
                for &at in parts.iter().filter_map(|(_, part)| index.get(part)) {
                    name.0 &= is_name(of(at));
                    name.1 |= is_part(of(at));
                }
            }
        }
        for (value, whole) in appended {
            match names.get(&whole) {
                Some((true, true)) => self.meets(value, uses::READ),
                _ => self.put(value, whole),
            }
        }
    }

    /// Remembers what the names of files that are built piece by piece are made
    /// of. `index` has the texts of the method.
    fn built(&mut self, index: &HashMap<Node, usize>) {
        let mut pieces: HashMap<Node, Vec<(usize, Node)>> = HashMap::default();
        for (&(whole, _), parts) in &self.parts {
            if self.builders.contains(&whole) {
                pieces.entry(whole).or_default().extend(parts);
            }
        }
        let texts = &self.found.texts;
        for (whole, mut parts) in pieces {
            parts.sort_unstable();
            let written = || {
                let known = parts.iter().filter_map(|(_, part)| index.get(part));
                known.map(|&at| texts[at].1.text.as_ref())
            };
            let is_bare = written().next().is_none();
            if parts.len() > 1
                && (is_bare || written().any(names_file))
                && !written().any(has_spaces)
            {
                let parts = parts.into_iter().map(|(_, part)| part).collect();
                self.found.files.made.push((whole, Made::Joined, parts));
            }
        }
        self.builders.clear();
    }

    /// Tells the texts from `first` on what they are a part of.
    fn wholes(&mut self, first: usize, first_said: usize) {
        for (&at, lines) in &self.arrays {
            self.lists.insert(at.0);
            self.parts.insert(at, lines.clone());
        }
        let index: HashMap<Node, usize> = (first..self.found.texts.len())
            .map(|at| (self.found.texts[at].0, at))
            .collect();
        self.append(&index);
        if !self.builders.is_empty() {
            self.built(&index);
        }
        self.tell_values(&index);
        self.tell_ids(&index, first_said);
        let mut nested = HashSet::default();
        for (&(whole, block), parts) in &self.parts {
            nested.extend(
                parts
                    .iter()
                    .filter(|(_, part)| *part != whole && self.parts.contains_key(&(*part, block)))
                    .map(|(_, part)| (*part, block)),
            );
        }
        // A text that is in several takes the first of them.
        let mut outer: Vec<_> = self.parts.keys().copied().collect();
        outer.retain(|whole| !nested.contains(whole));
        outer.sort_unstable();
        for (whole, block) in outer {
            let mut text = String::new();
            let mut texts = Vec::new();
            self.say(whole, block, &index, &mut text, &mut texts, 8);
            // Words below each other are choices, and no sentence.
            let is_choice =
                self.lists.contains(&whole) && text.lines().all(|line| !line.trim().contains(' '));
            if !is_choice && texts.len() + text.matches('\u{1}').count() > 1 {
                for at in texts {
                    let known = &mut self.found.texts[at].1;
                    if known.text != text && known.whole.is_none() {
                        known.whole = Some(text.clone());
                    }
                }
            }
        }
    }

    /// Says what goes into the texts of a method. `index` has their places in
    /// `found`.
    fn tell_values(&mut self, index: &HashMap<Node, usize>) {
        for (key, puts) in std::mem::take(&mut self.lines) {
            let values = puts.iter().map(|put| self.what(put, index)).collect();
            self.found.values.push((key, values));
        }
        for (node, puts) in std::mem::take(&mut self.puts) {
            let Some(&at) = index.get(&node) else {
                continue;
            };
            let mut values: Vec<LineValue> = puts.iter().map(|put| self.what(put, index)).collect();
            let text = &mut self.found.texts[at].1;
            values::read(&text.text, &mut values);
            match text.values.is_empty() {
                true => text.values = values,
                false => values::both(&mut text.values, values),
            }
        }
    }

    /// What a value is that goes into a text: what the call that gave it says,
    /// or the few texts it can be.
    fn what(&self, put: &Put, index: &HashMap<Node, usize>) -> LineValue {
        const FEW: usize = 6;
        const LONGEST: usize = 40;
        let vague = put.kind.clone();
        if !matches!(vague, LineValue::Unknown | LineValue::Text) {
            return vague;
        }
        if put.node == COLOR {
            return LineValue::Style;
        }
        let mut texts: Vec<String> = Vec::new();
        let mut nodes = vec![put.node];
        let mut next = 0;
        while let Some(&node) = nodes.get(next) {
            next += 1;
            if self.unsure.contains(&node) {
                return vague;
            }
            if let Some(chosen) = self.chosen.get(&node) {
                let new: Vec<Node> = chosen
                    .iter()
                    .filter(|n| !nodes.contains(n))
                    .copied()
                    .collect();
                nodes.extend(new);
                continue;
            }
            let text = match (node, index.get(&node)) {
                (EMPTY, _) => "",
                (_, Some(&at)) => self.found.texts[at].1.text.as_ref(),
                _ => return vague,
            };
            if text.contains('\u{1}') || text.len() > LONGEST || texts.len() == FEW {
                return vague;
            }
            if !texts.iter().any(|known| known == text) {
                texts.push(text.to_owned());
            }
        }
        LineValue::one_of(texts)
    }

    /// Says what the code calls the things its texts are about: what a call
    /// gets with a text and looks like a name.
    fn tell_ids(&mut self, index: &HashMap<Node, usize>, first_said: usize) {
        const FEW: usize = 3;
        let mut groups = std::mem::take(&mut self.groups);
        for lines in self.arrays.values() {
            groups.extend(lines.iter().map(|(_, node)| *node));
            groups.push(NOTHING);
        }
        if groups.is_empty() || index.len() < 2 {
            return;
        }
        let said = self.found.said[first_said..].iter();
        let inside: HashMap<Node, Node> =
            said.map(|&(text, component)| (component, text)).collect();
        let mut known: Vec<usize> = Vec::new();
        for group in groups.split(|node| *node == NOTHING) {
            known.clear();
            known.extend(group.iter().filter_map(|node| {
                let text = index.get(node).or_else(|| index.get(inside.get(node)?));
                text.copied()
            }));
            if known.len() < 2 {
                continue;
            }
            let of = |at: usize| self.found.texts[at].1.text.as_ref();
            let one_that = |is: fn(&str) -> bool| {
                let mut names = known.iter().copied().filter(|&at| is(of(at)));
                (names.next(), names.next())
            };
            let name = match one_that(shape::is_id) {
                (None, _) => one_that(shape::is_constant),
                names => names,
            };
            let (Some(name), None) = name else {
                continue;
            };
            known.retain(|&at| at != name && shape::is_translatable(of(at)));
            if known.len() > FEW {
                continue;
            }
            let id = self.found.texts[name].1.text.clone();
            for &at in &known {
                self.found.texts[at].1.id.get_or_insert_with(|| id.clone());
            }
        }
    }

    fn say(
        &self,
        whole: Node,
        block: usize,
        index: &HashMap<Node, usize>,
        text: &mut String,
        texts: &mut Vec<usize>,
        deeper: usize,
    ) {
        const LONGEST: usize = 600;
        let Some(parts) = self.parts.get(&(whole, block)) else {
            return;
        };
        let is_list = self.lists.contains(&whole);
        for (_, part) in parts {
            let before = text.len();
            if before > LONGEST {
                return;
            }
            if is_list && before > 0 {
                text.push('\n');
            }
            if let Some(&at) = index.get(part) {
                text.push_str(&self.found.texts[at].1.text);
                texts.push(at);
            } else if deeper > 0 && *part != whole && self.parts.contains_key(&(*part, block)) {
                self.say(*part, block, index, text, texts, deeper - 1);
            } else if is_list || text.ends_with('\u{1}') {
                // A line that is made elsewhere tells nobody anything.
                text.truncate(before);
            } else {
                text.push('\u{1}');
            }
        }
    }
}

impl Blocks<'_> {
    /// The code goes on at `place` with `slots`.
    fn enter(&mut self, walk: &mut Walk, place: usize, slots: &[Node]) -> Option<()> {
        let block = *self.at.get(place)?;
        if block == NO_BLOCK {
            return None;
        }
        let block = block as usize;
        let Some(entry) = &mut self.entries[block] else {
            self.entries[block] = Some(Entry {
                slots: slots.to_vec(),
                joined: vec![false; slots.len()],
            });
            self.next.insert(block);
            return Some(());
        };
        if entry.slots.len() != slots.len() {
            return None;
        }
        let mut changed = false;
        for ((known, joined), &value) in entry.slots.iter_mut().zip(&mut entry.joined).zip(slots) {
            if (value == NOTHING) != (*known == NOTHING) {
                let known = value.max(*known);
                if walk.unsure.last() != Some(&known) {
                    walk.unsure.push(known);
                }
            }
            if value == *known || value == NOTHING {
                continue;
            }
            if *joined {
                walk.flow(value, *known);
                walk.choose(*known, value);
            } else if *known == NOTHING {
                *known = value;
                changed = true;
            } else {
                let node = walk.node();
                for value in [*known, value] {
                    walk.flow(value, node);
                    walk.choose(node, value);
                }
                *known = node;
                *joined = true;
                changed = true;
            }
        }
        if changed {
            self.next.insert(block);
        }
        Some(())
    }

    /// Something fails, and the code goes on at `place` with the local
    /// variables and what was thrown.
    fn fail(&mut self, walk: &mut Walk, place: usize, slots: &[Node]) {
        let mut thrown = slots[..self.locals].to_vec();
        thrown.push(NOTHING);
        let _ = self.enter(walk, place, &thrown);
    }
}

/// Whether a joined text looks like the name of something, `textures/\1.png`:
/// only small letters, digits and what is between them. The game mod has the
/// same rule and does not follow such a one.
fn is_name(recipe: &str) -> bool {
    recipe.chars().any(|c| c != '\u{1}')
        && recipe.chars().all(
            |c| matches!(c, 'a'..='z' | '0'..='9' | '_' | '-' | '.' | '/' | ':' | '#' | '\u{1}'),
        )
}

/// Whether a text can be a part of the name of a file.
fn names_file(text: &str) -> bool {
    text.contains(['/', '.', ':', '\\']) && !has_spaces(text)
}

fn has_spaces(text: &str) -> bool {
    text.contains(char::is_whitespace)
}

fn is_color(desc: &str) -> bool {
    matches!(
        desc.rsplit('/').next(),
        Some("ChatFormatting;" | "TextFormatting;" | "EnumChatFormatting;" | "class_124;")
    )
}

/// `dup` and its like, and `swap`.
fn shuffle(slots: &mut Vec<Node>, locals: usize, opcode: u8) -> Option<()> {
    // How many are copied, and how far below them the copies go.
    let (copied, under) = match opcode {
        op::DUP => (1, 0),
        op::DUP_X1 => (1, 1),
        op::DUP_X2 => (1, 2),
        op::DUP2 => (2, 0),
        op::DUP2_X1 => (2, 1),
        op::DUP2_X2 => (2, 2),
        _ => {
            let top = slots.len();
            if top < locals + 2 {
                return None;
            }
            slots.swap(top - 1, top - 2);
            return Some(());
        }
    };
    let top = slots.len();
    if top < locals + copied + under {
        return None;
    }
    slots.extend_from_within(top - copied..);
    slots[top - copied - under..].rotate_right(copied);
    Some(())
}

fn give(slots: &mut Vec<Node>, desc: &str, value: Node) {
    match places(desc) {
        0 => {}
        1 if is_reference(desc) => slots.push(value),
        places => slots.extend(std::iter::repeat_n(NOTHING, places)),
    }
}

/// The descriptor of what a method gives.
fn gives(desc: &str) -> &str {
    desc.rsplit(')').next().unwrap_or_default()
}

/// Whether a value of this type is a text or has some in it.
fn is_text(desc: &str) -> bool {
    match class_of(desc.trim_start_matches('[')) {
        "java/lang/String"
        | "java/lang/CharSequence"
        | "java/lang/Object"
        | "java/lang/Iterable" => true,
        class => {
            class.starts_with("java/util/")
                && !matches!(class, "java/util/Locale" | "java/util/UUID")
        }
    }
}

/// What the game shows a text as, by its names in all versions.
fn is_component(desc: &str) -> bool {
    let class = class_of(desc.trim_start_matches('['));
    let Some(rest) = class.strip_prefix("net/minecraft/") else {
        return false;
    };
    matches!(
        rest.rsplit('/').next().unwrap_or(rest),
        "Component"
            | "MutableComponent"
            | "FormattedText"
            | "FormattedCharSequence"
            | "TextComponent"
            | "TranslatableComponent"
            | "ITextComponent"
            | "IFormattableTextComponent"
            | "ITextProperties"
            | "IReorderingProcessor"
            | "StringTextComponent"
            | "TextComponentString"
            | "class_2561"
            | "class_5250"
            | "class_5348"
            | "class_5481"
    )
}

fn is_function(desc: &str) -> bool {
    let class = class_of(desc);
    class.starts_with("java/util/function/")
        || class.starts_with("kotlin/jvm/functions/")
        || class.starts_with("scala/Function")
        || matches!(
            class,
            "java/lang/Runnable"
                | "java/util/Comparator"
                | "java/util/concurrent/Callable"
                | "java/util/stream/Collector"
                | "com/google/common/base/Function"
                | "com/google/common/base/Supplier"
        )
}
