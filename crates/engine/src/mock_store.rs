//! `vc mock`'s CRUD store (D998). In one api file, `POST C` and at least one of `GET`, `PUT`,
//! `PATCH` or `DELETE` on `C/${var.<id>}` make a resource. One task owns every resource's
//! items and is reached through a channel with a `oneshot` reply, so there is no lock.

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::IndexMap;
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use vc_interfaces::Random;
use vc_model::{ApiId, Method, Namespace, Program, Segment, TemplateValue};
use vc_template::{FakeCx, sample_of_schema};

use crate::mock_faults::Draws;
use crate::mock_routes::{Piece, Route, Routes, alike};

/// What a call does to its resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Create,
    List,
    Read,
    Replace,
    Merge,
    Remove,
}

/// The resources a route table holds: each api's resource and op, and each resource's id field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub ops: HashMap<ApiId, (usize, Op)>,
    pub id_fields: Vec<String>,
}

/// The op an item route's method gives.
const ITEM_OPS: [(Method, Op); 4] =
    [(Method::Get, Op::Read), (Method::Put, Op::Replace), (Method::Patch, Op::Merge), (Method::Delete, Op::Remove)];

impl Plan {
    /// The resources of `routes`.
    pub fn new(program: &Program, routes: &Routes) -> Self {
        let mut plan = Self::default();
        for create in routes.all().iter().filter(|route| route.method == Method::Post) {
            let ops = ops_of(program, routes, create);
            if ops.len() < 2 || plan.ops.contains_key(&create.api) {
                continue;
            }
            let resource = plan.id_fields.len();
            plan.id_fields.push(id_field(program, create.api));
            for (api, op) in ops {
                plan.ops.entry(api).or_insert((resource, op));
            }
        }
        plan
    }
}

/// The ops of the resource `create` makes: its items' (at least one for a resource), the
/// lists', and its own last.
fn ops_of(program: &Program, routes: &Routes, create: &Route) -> Vec<(ApiId, Op)> {
    let file = |route: &Route| program.apis.get(&route.api).map(|api| api.group);
    let same_file = routes.all().iter().filter(|route| file(route) == file(create));
    let mut ops: Vec<(ApiId, Op)> = Vec::new();
    for route in same_file {
        let item =
            ITEM_OPS.iter().find(|(method, _)| *method == route.method && is_item(&route.pieces, &create.pieces));
        if let Some((_, op)) = item {
            ops.insert(0, (route.api, *op));
        } else if route.method == Method::Get && alike(&route.pieces, &create.pieces) {
            ops.push((route.api, Op::List));
        }
    }
    if !ops.iter().any(|(_, op)| *op != Op::List) {
        return Vec::new();
    }
    ops.push((create.api, Op::Create));
    ops
}

/// Whether `pieces` is `collection` plus one reference segment.
fn is_item(pieces: &[Piece], collection: &[Piece]) -> bool {
    match pieces.split_last() {
        Some((Piece::Any(_), head)) => alike(head, collection),
        _ => false,
    }
}

/// The field the create api's save of the item's id reads from `response.body`, else `id`.
fn id_field(program: &Program, create: ApiId) -> String {
    let saves = program.apis.get(&create).map(|api| api.save.values.values()).into_iter().flatten();
    let read = saves.filter_map(|value| match value {
        TemplateValue::String(template) => template.single_ref(),
        _ => None,
    });
    let field = read.filter(|reference| reference.ns == Namespace::Response).find_map(|reference| {
        match reference.path.segments.as_slice() {
            [Segment::Key(body), Segment::Key(field)] if body == "body" => Some(field.clone()),
            _ => None,
        }
    });
    field.unwrap_or_else(|| "id".to_owned())
}

/// One call to the store.
#[derive(Debug)]
pub struct Call {
    pub resource: usize,
    pub op: Op,
    /// The item's id, from the path.
    pub key: Option<String>,
    /// The request's JSON body.
    pub sent: Option<Value>,
    /// The body the answer made, for a create.
    pub made: Option<Value>,
}

/// What the store did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    /// The item, as stored now.
    Item(Value),
    /// Every item, in creation order.
    Items(Vec<Value>),
    /// The item was removed.
    Gone,
    /// There is no such item.
    Missing,
    /// A create sent an id an item already holds.
    Taken(String),
}

/// A handle to the store task.
#[derive(Clone, Debug)]
pub struct Store(mpsc::UnboundedSender<(Call, oneshot::Sender<Done>)>);

impl Store {
    /// Starts the store task, empty, on the current runtime.
    pub fn spawn(id_fields: Vec<String>, random: Arc<dyn Random>) -> Self {
        let (sender, mut receiver) = mpsc::unbounded_channel::<(Call, oneshot::Sender<Done>)>();
        let mut items = Items { id_fields, random: Draws(random), held: Vec::new() };
        tokio::spawn(async move {
            while let Some((call, reply)) = receiver.recv().await {
                // A caller that has gone needs no answer.
                let _ = reply.send(items.apply(call));
            }
        });
        Self(sender)
    }

    /// What the store does with `call`; `Missing` when the task has stopped.
    pub async fn ask(&self, call: Call) -> Done {
        let (reply, answer) = oneshot::channel();
        if self.0.send((call, reply)).is_err() {
            return Done::Missing;
        }
        answer.await.unwrap_or(Done::Missing)
    }
}

/// One resource's items by id, with its next whole-number id.
type Held = (IndexMap<String, Value>, u64);

/// The task's state: each resource's items by id, with the next whole-number id.
struct Items {
    id_fields: Vec<String>,
    random: Draws,
    held: Vec<Held>,
}

impl Items {
    fn apply(&mut self, call: Call) -> Done {
        let field = self.id_fields.get(call.resource).cloned().unwrap_or_else(|| "id".to_owned());
        let held = self.held.get_mut(call.resource).map(|(items, _)| items);
        match (call.op, held) {
            (Op::Create, _) => self.create(call, &field),
            (Op::List, Some(items)) => Done::Items(items.values().cloned().collect()),
            (Op::List, None) => Done::Items(Vec::new()),
            (_, Some(items)) => change(items, call, &field),
            (_, None) => Done::Missing,
        }
    }

    /// Stores a new item. A client id is kept, and a whole-number one moves the next generated
    /// number past it; a client id already held is `Taken`.
    fn create(&mut self, call: Call, field: &str) -> Done {
        while self.held.len() <= call.resource {
            self.held.push((IndexMap::new(), 1));
        }
        let made = call.made.filter(Value::is_object).unwrap_or_else(|| json!({}));
        let given = call.sent.as_ref().and_then(|sent| sent.get(field)).filter(|id| !id.is_null()).cloned();
        let Some((items, next)) = self.held.get_mut(call.resource) else { return Done::Missing };
        let id = match given {
            Some(id) if items.contains_key(&key(&id)) => return Done::Taken(key(&id)),
            Some(id) => {
                if let Some(number) = id.as_u64() {
                    *next = (*next).max(number.saturating_add(1));
                }
                id
            }
            None if matches!(made.get(field), Some(Value::Number(_))) => Value::from(free_number(items, next)),
            None => sample_of_schema(
                &json!({"type": "string", "format": "uuid"}),
                &Value::Null,
                &FakeCx::new(&self.random, 0),
            ),
        };
        let item = with_id(made, field, id.clone());
        items.insert(key(&id), item.clone());
        Done::Item(item)
    }
}

/// The next whole number no item holds, and `next` moved past it.
fn free_number(items: &IndexMap<String, Value>, next: &mut u64) -> u64 {
    while *next < u64::MAX && items.contains_key(&next.to_string()) {
        *next = next.saturating_add(1);
    }
    let id = *next;
    *next = next.saturating_add(1);
    id
}

/// A read, replace, merge or remove of the item `call.key` names.
fn change(items: &mut IndexMap<String, Value>, call: Call, field: &str) -> Done {
    let Some(key) = call.key.as_deref() else { return Done::Missing };
    let Some(item) = items.get_mut(key) else { return Done::Missing };
    match (call.op, call.sent) {
        (Op::Remove, _) => {
            items.shift_remove(key);
            Done::Gone
        }
        (Op::Replace, Some(sent @ Value::Object(_))) => {
            *item = with_id(sent, field, item.get(field).cloned().unwrap_or(Value::Null));
            Done::Item(item.clone())
        }
        (Op::Merge, Some(sent @ Value::Object(_))) => {
            *item = vc_template::extend(item.take(), sent, &[]).unwrap_or(Value::Null);
            Done::Item(item.clone())
        }
        _ => Done::Item(item.clone()),
    }
}

/// `item` with `id` in its id field.
fn with_id(item: Value, field: &str, id: Value) -> Value {
    let mut item = if let Value::Object(map) = item { map } else { serde_json::Map::new() };
    item.insert(field.to_owned(), id);
    Value::Object(item)
}

/// An id as the path writes it.
fn key(id: &Value) -> String {
    match id {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

#[cfg(test)]
#[path = "mock_store_tests.rs"]
mod tests;
