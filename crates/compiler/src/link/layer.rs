//! The levels that can set a var at a spot, per profile, with what each definition holds.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use vc_model::{FileKind, SourceSpan, TemplateValue};
use vc_parser::Node;
use vc_template::ValueType;

use super::columns::Columns;
use super::project;
use super::project::Source;
use crate::parts::Piece;

/// What a definition holds, when it is a literal; `None` when it is only known at run time.
pub type Type = Option<ValueType>;

/// A name a level sets for every profile.
#[derive(Clone, Copy, Debug)]
struct Def {
    ty: Type,
    /// The value its base `vars` define it to; `None` when a save sets it, so it has no value
    /// before the run.
    written: Option<SourceSpan>,
}

/// One level: the names it sets for every profile, and those it sets for one profile only.
#[derive(Debug, Default)]
pub struct Layer {
    all: HashMap<String, Def>,
    by_profile: HashMap<String, HashMap<String, Def>>,
    /// The example columns of a test: vars with no definition and no save.
    columns: HashSet<String>,
    /// Sets any name: the example columns of rows only known at run time.
    open: bool,
}

/// Where a var's value comes from before the run starts.
pub enum Origin {
    /// A `vars` definition at the level `at` (0 is the innermost): the profile's own, when the
    /// lookup names a profile that defines it there, else the base one.
    Defined {
        /// The value it is defined to.
        value: SourceSpan,
        /// The level that defines it, counted from the innermost.
        at: usize,
    },
    /// Only a save sets it.
    Saved,
    /// No level sets it.
    Unset,
}

impl Layer {
    /// A level setting `names` for every profile, to values known only at run time: saves.
    pub fn names(names: impl IntoIterator<Item = String>) -> Self {
        let saved = Def { ty: None, written: None };
        Self { all: names.into_iter().map(|name| (name, saved)).collect(), ..Self::default() }
    }

    /// The level a test's example columns make: the names of rows known now, else any name.
    pub fn columns(columns: Columns) -> Self {
        match columns {
            Columns::Known(names) => Self { columns: names.into_iter().collect(), ..Self::default() },
            Columns::Open => Self { open: true, ..Self::default() },
        }
    }

    /// A test's own level: its `matrix` vars, each a literal value of one cell (D1314), then its
    /// `vars`, which V2223 keeps apart from them.
    pub fn test(source: &Source<'_>, test: &Node) -> Self {
        let vars = test.get("matrix").map(Node::entries).unwrap_or_default();
        let cell = |entry: &vc_parser::Entry| (entry.key.clone(), Def { ty: None, written: Some(entry.value.span) });
        let mut layer = Self { all: vars.iter().map(cell).collect(), ..Self::default() };
        layer.absorb(&Self::vars(source, test));
        layer
    }

    /// The `vars` of `node`, and the `vars` of each entry in its `profiles` list.
    pub fn vars(source: &Source<'_>, node: &Node) -> Self {
        let base = defs(source, node.get("vars")).map(|(name, ty, at)| (name, Def { ty, written: Some(at) }));
        let mut layer = Self { all: base.collect(), ..Self::default() };
        let name = if source.kind == FileKind::Config { "id" } else { "profile" };
        for profile in project::list(node, "profiles") {
            let Some(id) = project::text(profile, name) else { continue };
            let names = defs(source, profile.get("vars")).map(|(name, ty, at)| (name, Def { ty, written: Some(at) }));
            layer.by_profile.entry(id.to_owned()).or_default().extend(names);
        }
        layer
    }

    /// Adds every name `other` sets; a definition in `other` stands in for one of the same name
    /// here, as the closer level.
    pub fn absorb(&mut self, other: &Self) {
        self.all.extend(other.all.iter().map(|(name, def)| (name.clone(), *def)));
        for (profile, names) in &other.by_profile {
            let mine = self.by_profile.entry(profile.clone()).or_default();
            mine.extend(names.iter().map(|(name, def)| (name.clone(), *def)));
        }
    }

    /// Whether a save sets `name` here.
    fn saves(&self, name: &str) -> bool {
        self.all.get(name).is_some_and(|def| def.written.is_none())
    }

    /// The definition of `name` here for `profile`: the profile's own, else the base one.
    fn def(&self, name: &str, profile: &str) -> Option<&Def> {
        self.by_profile.get(profile).and_then(|names| names.get(name)).or_else(|| self.all.get(name))
    }

    fn sets(&self, name: &str, profile: &str) -> bool {
        self.open
            || self.columns.contains(name)
            || self.all.contains_key(name)
            || self.by_profile.get(profile).is_some_and(|names| names.contains_key(name))
    }

    /// Whether this level sets `name` for `profile` other than by the definition whose value
    /// holds `within`: a value that reads its own name sets nothing for itself (D974).
    ///
    /// Checks the base names before the profile's, so most lookups stop at one hash.
    fn sets_outside(&self, name: &str, profile: &str, within: SourceSpan) -> bool {
        if self.open || self.columns.contains(name) {
            return true;
        }
        let own = |def: &Def| def.written.is_some_and(|at| holds(at, within));
        if self.all.get(name).is_some_and(|def| !own(def)) {
            return true;
        }
        self.by_profile.get(profile).and_then(|names| names.get(name)).is_some_and(|def| !own(def))
    }

    /// Whether this level sets `name` for at least one of `profiles`.
    fn sets_for_any(&self, name: &str, profiles: &[String]) -> bool {
        self.open
            || self.columns.contains(name)
            || self.all.contains_key(name)
            || (!self.by_profile.is_empty()
                && profiles
                    .iter()
                    .any(|profile| self.by_profile.get(profile).is_some_and(|names| names.contains_key(name))))
    }

    fn types<'s>(&'s self, name: &'s str) -> impl Iterator<Item = Type> + 's {
        let profiles = self.by_profile.values().filter_map(move |names| names.get(name)).map(|def| def.ty);
        self.all.get(name).map(|def| def.ty).into_iter().chain(profiles)
    }

    fn names_for<'s>(&'s self, profile: &'s str) -> impl Iterator<Item = &'s str> + 's {
        let profiles = self.by_profile.get(profile).into_iter().flat_map(HashMap::keys);
        self.all.keys().chain(&self.columns).chain(profiles).map(String::as_str)
    }
}

/// Whether `outer` holds `inner`, in the same file.
fn holds(outer: SourceSpan, inner: SourceSpan) -> bool {
    outer.file == inner.file && outer.start.offset <= inner.start.offset && inner.end.offset <= outer.end.offset
}

/// The name in each entry of a `vars` map, with its type and value.
fn defs<'n>(source: &'n Source<'_>, vars: Option<&'n Node>) -> impl Iterator<Item = (String, Type, SourceSpan)> + 'n {
    let entries = vars.map(Node::entries).unwrap_or_default();
    entries.iter().map(|entry| (entry.key.clone(), source.piece(&entry.value).and_then(piece_type), entry.value.span))
}

/// What a var's value holds, when that is known without running; a var is always a value.
const fn piece_type(piece: &Piece) -> Type {
    match piece {
        Piece::Value(value) => value_type(value),
        _ => None,
    }
}

const fn value_type(value: &TemplateValue) -> Type {
    match value {
        TemplateValue::Bool(_) => Some(ValueType::Bool),
        TemplateValue::Number(_) => Some(ValueType::Number),
        TemplateValue::String(template) if template.single_ref().is_none() => Some(ValueType::Text),
        TemplateValue::List(_) => Some(ValueType::List),
        TemplateValue::Map(_) => Some(ValueType::Object),
        _ => None,
    }
}

/// The levels a spot sees, and the action ids that have run before it in its test or block.
#[derive(Clone, Debug, Default)]
pub struct Scope<'a> {
    layers: Vec<Rc<Layer>>,
    /// The ids of the actions that ran earlier in the same test or block.
    pub steps: Vec<&'a str>,
}

impl<'a> Scope<'a> {
    /// This scope with one more level.
    #[must_use]
    pub fn with(&self, layer: Layer) -> Self {
        let mut scope = self.clone();
        scope.layers.push(Rc::new(layer));
        scope
    }

    /// This scope with one more level, shared with other scopes.
    #[must_use]
    pub fn with_shared(&self, layer: Rc<Layer>) -> Self {
        let mut scope = self.clone();
        scope.layers.push(layer);
        scope
    }

    /// Adds a level.
    pub fn push(&mut self, layer: Layer) {
        self.layers.push(Rc::new(layer));
    }

    /// Whether some level sets `name` for `profile`.
    pub fn sets(&self, name: &str, profile: &str) -> bool {
        self.layers.iter().any(|layer| layer.sets(name, profile))
    }

    /// Whether some level sets `name` for at least one of `profiles`: one pass over the levels
    /// instead of one per profile.
    pub fn sets_for_any(&self, name: &str, profiles: &[String]) -> bool {
        !profiles.is_empty() && self.layers.iter().any(|layer| layer.sets_for_any(name, profiles))
    }

    /// Whether some level sets `name` for `profile`, not counting the definition whose value
    /// holds `within`.
    pub fn sets_outside(&self, name: &str, profile: &str, within: SourceSpan) -> bool {
        self.layers.iter().any(|layer| layer.sets_outside(name, profile, within))
    }

    /// Every name set for `profile`, sorted.
    pub fn names<'s>(&'s self, profile: &'s str) -> Vec<&'s str> {
        let mut names: Vec<&str> = self.layers.iter().flat_map(|layer| layer.names_for(profile)).collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// Where `name`'s value comes from before the run under `profile`, looked up from the level
    /// `from` out (0 is the innermost): the first level whose `vars` define it, a profile's own
    /// before the base ones; else `Saved` when a save at one of those levels sets it, as the
    /// lookup would find it once the save ran. Saves have no value yet, so their levels are
    /// passed over, which leaves the order the engine renders rows in (`Scope::of_test`): the
    /// test's vars, its file's, the config's. The profile `""` reads the base `vars` alone.
    pub fn origin(&self, name: &str, (from, profile): (usize, &str)) -> Origin {
        let levels = || self.layers.iter().rev().enumerate().skip(from);
        let written = |layer: &Layer| layer.def(name, profile)?.written;
        if let Some((at, value)) = levels().find_map(|(at, layer)| Some((at, written(layer)?))) {
            return Origin::Defined { value, at };
        }
        if levels().any(|(_, layer)| layer.saves(name)) { Origin::Saved } else { Origin::Unset }
    }

    /// The type of `name` when every definition of it is a literal of that one type.
    pub fn ty(&self, name: &str) -> Type {
        let mut types = self.layers.iter().flat_map(|layer| layer.types(name));
        let first = types.next()??;
        types.all(|ty| ty == Some(first)).then_some(first)
    }

    /// Whether `id` ran earlier in this test or block.
    pub fn ran(&self, id: &str) -> bool {
        self.steps.contains(&id)
    }

    /// Records that the action `id` has run.
    pub fn ran_now(&mut self, id: Option<&'a str>) {
        self.steps.extend(id);
    }
}
