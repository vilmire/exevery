//! Local receipts, oldest first. Removing a lower layer transfers its baseline
//! to the next owner of each setting. Only unshadowed changes reach the files.
use super::*;

#[derive(Default)]
pub struct Layers {
    items: Vec<Value>,
    parked: Vec<Value>,
    target: String,
    slot: String,
    registry: Option<String>,
}

impl Layers {
    // A route identifies the owner, while several routes can write the
    // same physical setting. Rebase those owners in commit order but never
    // expose another route's history or let a caller select its receipts.
    pub(super) fn read(
        value: &Value,
        target: &str,
        scope: &str,
        slot: &str,
        registry: Option<&str>,
    ) -> Result<Self> {
        let mut stack = Self {
            target: target.into(),
            slot: slot.into(),
            registry: registry.map(str::to_owned),
            ..Default::default()
        };
        if value.is_null() {
            return Ok(stack);
        }
        let mut head = value.clone();
        let mut heads: Vec<Value> = head
            .as_object_mut()
            .context("Invalid history")?
            .remove("parked")
            .map(serde_json::from_value)
            .transpose()?
            .unwrap_or_default();
        heads.push(head);
        let mut ids = BTreeSet::new();
        // Launch overrides follow the registration across executable moves.
        // Old receipts numbered each path independently, so use their commit
        // times to merge those lists once, then keep the shared order.
        let launch = scope == "launch";
        let merge_paths = launch && heads.iter().any(|h| h["slot"] != heads[0]["slot"]);
        for mut head in heads {
            let owner = head["target"]
                .as_str()
                .context("Invalid history")?
                .to_owned();
            let original_slot = head["slot"].clone();
            // Windows registry overrides follow the executable name. Files
            // in different directories must keep independent baselines.
            let shared_registry =
                owner != target && registry.is_some_and(|id| head["registrySlot"] == id);
            if !launch && !shared_registry && owner != target && original_slot != slot {
                stack.parked.push(head);
                continue;
            }
            let mut rows: Vec<Value> = head
                .as_object_mut()
                .context("Invalid history")?
                .remove("prior")
                .map(serde_json::from_value)
                .transpose()?
                .unwrap_or_default();
            if head.get("id").is_none() {
                head["id"] = json!(digest(&json!([scope, head])));
            }
            rows.push(head);
            for mut item in rows {
                let id = item["id"].as_str().context("Invalid history")?.to_owned();
                ensure!(
                    item["target"] == owner
                        && id.len() == 64
                        && ids.insert(id)
                        && item.get("slot").is_none_or(|s| {
                            if launch || shared_registry {
                                *s == original_slot
                            } else {
                                s == slot
                            }
                        }),
                    "Invalid history"
                );
                if !shared_registry {
                    item["slot"] = json!(slot);
                }
                stack.items.push(item);
            }
        }
        stack.items.sort_by_key(|r| {
            let time = if merge_paths {
                r["time"].as_u64().unwrap_or_default()
            } else {
                0
            };
            (time, r["order"].as_u64().unwrap_or_default())
        });
        Ok(stack)
    }

    pub fn check_changes(&self, changes: &[Value]) -> Result<()> {
        self.check_claims(changes, false, None)
    }

    pub(super) fn check_restore(&self, changes: &[Value], args: Option<&Value>) -> Result<()> {
        self.check_claims(changes, true, args)
    }

    fn check_claims(&self, changes: &[Value], restoring: bool, args: Option<&Value>) -> Result<()> {
        for change in changes {
            let field = change["field"].as_str().context("Invalid field")?;
            let registry_key = matches!(field, "windowsVersion" | "largeAddressAware");
            // Legacy owners with no known storage location cannot be rebased.
            for head in self.parked.iter().filter(|r| {
                r.get("slot").is_none() || (registry_key && r.get("registrySlot").is_none())
            }) {
                for item in
                    std::iter::once(head).chain(head["prior"].as_array().into_iter().flatten())
                {
                    ensure!(claim(item, field)?.is_none(), "Shared recipe setting");
                }
            }
            for owner in
                self.items.iter().rev().filter(|r| {
                    r["target"] != self.target && (registry_key || r["slot"] == self.slot)
                })
            {
                let Some(entry) = claim(owner, field)? else {
                    continue;
                };
                // A shared override can cover several older choices. Removing
                // its last owner may reveal the newest one, never replace it.
                ensure!(
                    restoring && restored(entry, field, &change["after"], args),
                    "Shared recipe setting"
                );
                break;
            }
        }
        Ok(())
    }

    pub fn push(
        &mut self,
        mut receipt: Value,
        id: &str,
        stamp: u64,
        diff: &[Value],
        batch: Option<&str>,
    ) -> Result<()> {
        ensure!(
            self.items
                .iter()
                .filter(|r| r["target"] == self.target)
                .count()
                < 128,
            "Too many applied recipes"
        );
        receipt["id"] = json!(id);
        if let Some(batch) = batch {
            receipt["batch"] = json!(batch);
        }
        receipt["slot"] = json!(self.slot);
        receipt["time"] = json!(stamp);
        receipt["summary"] = json!(
            diff.iter()
                .map(|c| json!({"field":c["field"],"value":c["after"]}))
                .collect::<Vec<_>>()
        );
        self.items.push(receipt);
        Ok(())
    }

    pub(super) fn finish(mut self) -> Value {
        let mut groups = BTreeMap::<String, Vec<Value>>::new();
        for (i, mut row) in self.items.into_iter().enumerate() {
            row["order"] = json!(i + 1);
            groups
                .entry(row["target"].as_str().unwrap().to_owned())
                .or_default()
                .push(row);
        }
        let mut current = None;
        for (owner, mut rows) in groups {
            let mut head = rows.pop().unwrap();
            if !rows.is_empty() {
                head["prior"] = Value::Array(rows);
            }
            if let Some(registry) = &self.registry {
                head["registrySlot"] = json!(registry);
            }
            if owner == self.target {
                current = Some(head);
            } else {
                self.parked.push(head);
            }
        }
        let Some(mut head) = current.or_else(|| self.parked.pop()) else {
            return Value::Null;
        };
        if !self.parked.is_empty() {
            head["parked"] = Value::Array(self.parked);
        }
        head
    }
    fn matches(&self, row: &Value, id: Option<&str>) -> bool {
        row["target"] == self.target && id.is_none_or(|id| row["id"] == id || row["batch"] == id)
    }
    pub(super) fn batch(&self, id: Option<&str>) -> bool {
        id.is_some_and(|id| {
            self.items
                .iter()
                .any(|r| r["target"] == self.target && r["batch"] == id)
        })
    }
    pub(super) fn ini(&self, name: &str) -> Option<&Value> {
        self.items
            .iter()
            .rev()
            .filter(|r| r["slot"] == self.slot)
            .map(|r| &r["ini"])
            .find(|ini| {
                ini["edits"].as_array().is_some_and(|edits| {
                    edits
                        .iter()
                        .any(|e| e["key"].as_str().and_then(settings_file::field) == Some(name))
                })
            })
    }
    pub fn component(&self, pack: &Value) -> Option<&Value> {
        self.items
            .iter()
            .rev()
            .filter(|r| r["slot"] == self.slot)
            .map(|r| &r["components"]["component"])
            .find(|c| c["pack"] == *pack)
    }
    pub(super) fn has_ini(&self) -> bool {
        self.items
            .iter()
            .any(|r| r["slot"] == self.slot && r["ini"].is_object())
    }
    pub(super) fn list(
        groups: &[(&str, &Self)],
        row: &Value,
        cfg: &Value,
        key: &str,
        unique: bool,
        ini: Option<&settings_file::Snapshot>,
    ) -> Vec<Value> {
        let mut by_id = BTreeMap::new();
        for (scope, layers) in groups {
            for (index, item) in layers.items.iter().enumerate() {
                if item["target"] != layers.target {
                    continue;
                }
                let id = item["id"].as_str().unwrap();
                let result = by_id
                    .entry(id)
                    .or_insert_with(|| json!({"id":id,"time":item["time"],"parts":[]}));
                if item["batch"].is_string() {
                    result["batch"] = item["batch"].clone();
                }
                let later = &layers.items[index + 1..];
                let state = if *scope == "program" {
                    ini.and_then(|s| program_status(s, item, later))
                        .unwrap_or("unknown")
                } else {
                    status(item, later, scope, row, cfg, key, unique)
                };
                result["parts"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"scope":scope,"summary":item["summary"],"status":state}));
            }
        }
        let mut rows: Vec<_> = by_id.into_values().collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r["time"].as_u64()));
        rows
    }

    pub(super) fn contains(&self, id: &str) -> bool {
        self.items.iter().any(|item| self.matches(item, Some(id)))
    }

    pub(super) fn take_program(&mut self, id: Option<&str>) -> Result<Value> {
        // Transfer shared baselines to later owners before planning a single
        // file operation per destination, even for a multi-layer undo.
        let batch = self.batch(id);
        let mut all = json!({"target":self.target});
        loop {
            let i = if batch {
                self.items.iter().position(|r| self.matches(r, id))
            } else {
                self.items.iter().rposition(|r| self.matches(r, id))
            }
            .context("No matching undo")?;
            let mut old = self.items.remove(i);
            program(&mut old, &mut self.items[i..])?;
            if !batch {
                return Ok(old);
            }
            if old["ini"].is_object() {
                if all["ini"].is_null() {
                    all["ini"] = old["ini"].clone();
                } else {
                    ensure!(
                        all["ini"]["file"] == old["ini"]["file"],
                        "Settings file changed"
                    );
                    all["ini"]["edits"]
                        .as_array_mut()
                        .context("Invalid history")?
                        .extend_from_slice(
                            old["ini"]["edits"].as_array().context("Invalid history")?,
                        );
                }
            }
            if old["components"]["component"].is_object() {
                ensure!(all["components"]["component"].is_null(), "Invalid history");
                all["components"]["component"] = old["components"]["component"].clone();
            }
            if old["components"]["registry"].is_object() {
                let reg = &old["components"]["registry"];
                if all["components"]["registry"].is_null() {
                    all["components"]["registry"] = reg.clone();
                } else {
                    let dest = &mut all["components"]["registry"];
                    if reg["created"] == true {
                        dest["created"] = json!(true);
                    }
                    for (key, value) in reg["values"].as_object().context("Invalid history")? {
                        ensure!(dest["values"].get(key).is_none(), "Invalid history");
                        dest["values"][key] = value.clone();
                    }
                }
            }
            if !self.batch(id) {
                return Ok(all);
            }
        }
    }
    pub(super) fn touches_display(&self, id: Option<&str>) -> bool {
        self.items
            .iter()
            .rev()
            .filter(|r| self.matches(r, id))
            .take(if self.batch(id) { usize::MAX } else { 1 })
            .any(|r| {
                r["changes"].as_array().is_some_and(|rows| {
                    rows.iter()
                        .any(|c| !matches!(c["field"].as_str(), Some("keys" | "controller")))
                })
            })
    }
    pub(super) fn take(
        &mut self,
        id: Option<&str>,
        launch: bool,
        key: &str,
        target: &Value,
    ) -> Result<Value> {
        let index = self
            .items
            .iter()
            .rposition(|item| self.matches(item, id))
            .context("No matching undo")?;
        let mut item = self.items.remove(index);
        rebase(
            &mut item,
            &mut self.items[index..],
            &mut self.parked,
            launch,
            key,
            target,
        )?;
        Ok(item)
    }
}

fn claim<'a>(owner: &'a Value, field: &str) -> Result<Option<&'a Value>> {
    let fields = owner["changes"]
        .as_array()
        .or_else(|| owner["summary"].as_array())
        .context("Invalid history")?;
    Ok(fields.iter().find(|row| {
        let key = &row["field"];
        key == field
            || key == "keys" && field.starts_with("KC_")
            || key == "controller"
                && (controller::recipe_button(field) || controller::RECIPE_AXES.contains(&field))
    }))
}

fn restored(entry: &Value, field: &str, value: &Value, args: Option<&Value>) -> bool {
    let Some(after) = entry.get("after") else {
        return entry.get("value") == Some(value);
    };
    match field {
        "args" => args.is_some_and(|v| after == &digest(v)),
        k if controller::recipe_button(k) => after["buttons"][field] == *value,
        k if controller::RECIPE_AXES.contains(&k) => after[field] == *value,
        key if key.starts_with("KC_") => after["key_map"][field] == *value,
        _ => display(field, after) == *value,
    }
}

fn transfer(a: &Value, b: &mut Value) {
    if a["after"] == b["before"] {
        b["before"] = a["before"].clone();
    }
}

pub(super) fn program(old: &mut Value, later: &mut [Value]) -> Result<()> {
    for layer in later {
        if old["slot"] == layer["slot"]
            && old["components"]["component"].is_object()
            && old["components"]["component"] == layer["components"]["component"]
        {
            old["components"]["component"] = Value::Null;
            if old["components"]["registry"].is_null() {
                old["components"] = Value::Null;
            }
        }
        if old["ini"].is_object() && old["ini"]["file"] == layer["ini"]["file"] {
            let edits = old["ini"]["edits"]
                .as_array_mut()
                .context("Invalid settings history")?;
            let next = layer["ini"]["edits"]
                .as_array_mut()
                .context("Invalid settings history")?;
            edits.retain(|edit| {
                if let Some(entry) = next
                    .iter_mut()
                    .find(|e| e["key"] == edit["key"] && e["section"] == edit["section"])
                {
                    transfer(edit, entry);
                    false
                } else {
                    true
                }
            });
            if edits.is_empty() {
                old["ini"] = Value::Null;
            }
        }
        if old["components"]["registry"].is_object() && layer["components"]["registry"].is_object()
        {
            let prior = &mut old["components"]["registry"];
            let other = &mut layer["components"]["registry"];
            if prior["created"] == true {
                other["created"] = json!(true);
                prior["created"] = json!(false);
            }
            let values = prior["values"]
                .as_object_mut()
                .context("Invalid registry history")?;
            values.retain(|key, value| {
                if let Some(entry) = other["values"].get_mut(key) {
                    transfer(value, entry);
                    false
                } else {
                    true
                }
            });
            if values.is_empty() {
                *prior = Value::Null;
                if old["components"]["component"].is_null() {
                    old["components"] = Value::Null;
                }
            }
        }
    }
    Ok(())
}

pub fn layout_paths(field: &str, baseline: &Value, after: &Value) -> Vec<Vec<String>> {
    let paths: Vec<Vec<String>> = if field == "keys" {
        [baseline, after]
            .into_iter()
            .filter_map(|v| v["key_map"].as_object())
            .flat_map(|m| m.keys())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|k| vec!["key_map".into(), k.clone()])
            .collect()
    } else {
        controller::RECIPE_AXES
            .iter()
            .map(|&k| vec![k.to_owned()])
            .chain(
                controller::CONTROLS
                    .into_iter()
                    .filter(|k| controller::recipe_button(k))
                    .map(|k| vec!["buttons".into(), k.to_owned()]),
            )
            .collect()
    };
    paths
        .into_iter()
        .filter(|p| lookup(baseline, p) != lookup(after, p))
        .collect()
}

fn changed_paths(field: &str, baseline: &Value, after: &Value) -> Vec<Vec<String>> {
    let mut paths = match field {
        "keys" | "controller" => return layout_paths(field, baseline, after),
        "fps" => vec![vec!["fps".into()]],
        _ => vec![vec![]],
    };
    paths.retain(|p| lookup(baseline, p) != lookup(after, p));
    paths
}
fn lookup<'a>(v: &'a Value, p: &[String]) -> &'a Value {
    p.iter().fold(v, |v, k| &v[k])
}
fn replace(v: &mut Value, p: &[String], before: &Value) -> Result<()> {
    let Some((key, rest)) = p.split_first() else {
        *v = before.clone();
        return Ok(());
    };
    let map = v.as_object_mut().context("Invalid layout history")?;
    if rest.is_empty() && before.get(key).is_none() {
        map.remove(key);
    } else {
        let child = map.get_mut(key).context("Missing layout field")?;
        replace(child, rest, &before[key])?;
        if before.get(key).is_none() && child.as_object().is_some_and(|v| v.is_empty()) {
            map.remove(key);
        }
    }
    Ok(())
}

// The saved snapshot is used only for the leaves this recipe changed. Never
// restore a whole profile over unrelated manual changes or new extension keys.
fn restore(field: &str, change: &Value, later: &mut [Value], current: &Value) -> Result<Value> {
    let after = &change["after"];
    let before = &change["before"];
    let base = change.get("base").unwrap_or(before);
    if before == after {
        return Ok(current.clone());
    }
    let mut paths = changed_paths(field, base, after);
    let mut dropped = false;
    for layer in later {
        let Some(next) = layer["changes"]
            .as_array_mut()
            .context("Invalid history")?
            .iter_mut()
            .find(|c| c["field"] == field)
        else {
            continue;
        };
        let original = next["before"].clone();
        let touched = changed_paths(field, &original, &next["after"]);
        let mut keep = Vec::new();
        for path in paths {
            if lookup(&original, &path) != lookup(after, &path) {
                dropped = true;
                continue;
            }
            replace(&mut next["before"], &path, base)?;
            let claimed = path.last().is_some_and(|key| {
                next["claimed"]
                    .as_array()
                    .is_some_and(|keys| keys.iter().any(|v| v == key))
            });
            if claimed || touched.contains(&path) || path.is_empty() || field == "fps" {
                dropped = true;
            } else {
                replace(&mut next["after"], &path, base)?;
                keep.push(path);
            }
        }
        if before.is_null() && next["before"] == *base {
            next["before"] = Value::Null;
            if !base.is_null() {
                next["base"] = base.clone();
            }
        }
        paths = keep;
        if paths.is_empty() {
            return Ok(current.clone());
        }
    }
    if !dropped && current == after {
        return Ok(before.clone());
    }
    let mut result = current.clone();
    for path in paths {
        if lookup(current, &path) == lookup(after, &path)
            && (path.is_empty() || current.is_object())
        {
            replace(&mut result, &path, base)?;
        }
    }
    Ok(result)
}

pub fn flag_id(v: &Value) -> Value {
    json!(digest(&json!(
        v.as_str().unwrap_or_default().to_ascii_lowercase()
    )))
}

// A user can append arguments after each layer. Only a digest of the
// complete original prefix proves where that layer ended. Bound the search
// by the number of flags it requested, never by the size of a manual tail.
fn argument_span(change: &Value, args: &[Value]) -> Option<(usize, usize)> {
    let start = usize::try_from(change["before"].as_u64()?).ok()?;
    if start > args.len() {
        return None;
    }
    let matches = |end: usize| digest(&json!(&args[..end])) == change["after"];
    let Some(requested) = change.get("base") else {
        // Legacy receipts did not identify the requested flags.
        return matches(args.len()).then_some((start, args.len()));
    };
    let requested = requested.as_array()?;
    let end = if matches(args.len()) {
        args.len()
    } else {
        (start
            ..=args
                .len()
                .saturating_sub(1)
                .min(start + requested.len().min(5)))
            .find(|end| matches(*end))?
    };
    // The prefix digest covers values, not the stored start offset.
    (end - start <= requested.len()
        && args[start..end]
            .iter()
            .all(|arg| requested.contains(&flag_id(arg))))
    .then_some((start, end))
}

fn args(change: &mut Value, later: &mut [Value], current: &Value) -> Result<()> {
    let Some(args) = current.as_array() else {
        return Ok(());
    };
    let mut following = vec![];
    for item in later {
        if let Some(c) = item["changes"]
            .as_array_mut()
            .context("Invalid history")?
            .iter_mut()
            .find(|c| c["field"] == "args")
        {
            following.push(c);
        }
    }
    let mut end = args.len();
    let mut spans = vec![];
    for c in following.iter().rev() {
        let Some(span) = argument_span(c, &args[..end]) else {
            return Ok(());
        };
        spans.push(span);
        end = span.0;
    }
    let Some((start, mut cursor)) = argument_span(change, &args[..end]) else {
        return Ok(());
    };
    let mut removed = args[start..cursor].to_vec();
    let mut kept = args[..start].to_vec();
    for (c, (first, stop)) in following.into_iter().zip(spans.into_iter().rev()) {
        kept.extend_from_slice(&args[cursor..first]);
        cursor = stop;
        c["before"] = json!(kept.len());
        // A flag explicitly requested by another layer remains owned by it.
        if let Some(wanted) = c["base"].as_array() {
            removed.retain(|arg| {
                if wanted.contains(&flag_id(arg)) {
                    kept.push(arg.clone());
                    false
                } else {
                    true
                }
            });
        }
        kept.extend_from_slice(&args[first..stop]);
        c["after"] = json!(digest(&json!(kept)));
    }
    kept.extend_from_slice(&args[cursor..]);
    change["before"] = json!({"removed":removed,"kept":kept});
    change["after"] = json!(digest(current));
    Ok(())
}

fn rebase(
    old: &mut Value,
    later: &mut [Value],
    parked: &mut [Value],
    launch: bool,
    key: &str,
    target: &Value,
) -> Result<()> {
    for change in old["changes"].as_array_mut().context("Invalid history")? {
        let field = change["field"]
            .as_str()
            .context("Invalid history")?
            .to_owned();
        let (map, name) = location(launch, &field, key)?;
        let current = if map.is_empty() {
            &target[name]
        } else {
            &target[map][name]
        };
        if field == "args" {
            args(change, later, current)?;
        } else {
            let next = restore(&field, change, later, current)?;
            change["before"] = next;
            change["after"] = current.clone();
            change.as_object_mut().unwrap().remove("base");
        }
    }
    // A different executable can still use the map that this layer
    // created. Pass on cleanup of the empty map, never the field value.
    for parent in old["created"].as_array().into_iter().flatten() {
        let mut inherit = |item: &mut Value| {
            if !item["changes"].as_array().into_iter().flatten().any(|c| {
                c["field"]
                    .as_str()
                    .and_then(|f| location(launch, f, key).ok())
                    .is_some_and(|(map, name)| parent == if map.is_empty() { name } else { map })
            }) {
                return false;
            }
            let Some(list) = item.get_mut("created").and_then(Value::as_array_mut) else {
                return false;
            };
            if !list.contains(parent) {
                list.push(parent.clone())
            }
            true
        };
        if later.iter_mut().any(&mut inherit) {
            continue;
        }
        for head in parked.iter_mut().filter(|r| r["slot"].is_string()) {
            if head
                .get_mut("prior")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
                .any(&mut inherit)
                || inherit(head)
            {
                break;
            }
        }
    }
    Ok(())
}

// The list is read on demand. Compare just this registration's leaves.
// File-backed settings are not inferred from an old receipt.
fn status(
    item: &Value,
    later: &[Value],
    scope: &str,
    row: &Value,
    cfg: &Value,
    key: &str,
    unique: bool,
) -> &'static str {
    let launch = scope == "launch";
    if !unique && !launch {
        return "unknown";
    }
    let Some(changes) = item["changes"].as_array() else {
        return "unknown";
    };
    let mut shadow = false;
    for change in changes {
        let Some(field) = change["field"].as_str() else {
            return "unknown";
        };
        let Ok((map, name)) = location(launch, field, key) else {
            return "unknown";
        };
        let target = if launch { row } else { cfg };
        let current = if map.is_empty() {
            &target[name]
        } else {
            &target[map][name]
        };
        let newer = || {
            later
                .iter()
                .flat_map(|r| r["changes"].as_array().into_iter().flatten())
                .filter(|v| v["field"] == field)
        };
        if field == "args" {
            let Some(args) = current.as_array() else {
                return "modified";
            };
            let end = newer()
                .next()
                .and_then(|c| c["before"].as_u64())
                .map_or(args.len(), |n| n as usize);
            if !args
                .get(..end)
                .is_some_and(|args| digest(&json!(args)) == change["after"])
            {
                return "modified";
            }
            continue;
        }
        let mut paths = changed_paths(
            field,
            change.get("base").unwrap_or(&change["before"]),
            &change["after"],
        );
        if matches!(field, "keys" | "controller") {
            for k in change["claimed"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                let path = match field {
                    "keys" => vec!["key_map".into(), k.to_owned()],
                    _ if controller::recipe_button(k) => vec!["buttons".into(), k.to_owned()],
                    _ => vec![k.to_owned()],
                };
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
        } else if paths.is_empty() {
            paths.push(if field == "fps" {
                vec!["fps".into()]
            } else {
                vec![]
            });
        }
        if field == "fps" && current["enabled"] == false {
            return "modified";
        }
        for path in paths {
            let expected = lookup(&change["after"], &path);
            if let Some(last) = newer().last() {
                let later_value = lookup(&last["after"], &path);
                if later_value != expected && later_value == lookup(current, &path) {
                    shadow = true;
                    continue;
                }
            }
            if lookup(current, &path) != expected {
                return "modified";
            }
        }
    }
    if shadow { "overridden" } else { "active" }
}

// A verified INI value cannot vouch for registry entries or installed components.
fn program_status(
    ini: &settings_file::Snapshot,
    item: &Value,
    later: &[Value],
) -> Option<&'static str> {
    let rows = item["summary"].as_array()?;
    if rows.is_empty() || !item["components"].is_null() {
        return None;
    }
    let mut state = "active";
    for entry in rows {
        let field = entry["field"].as_str()?;
        let value = ini.current(&item["ini"], field).ok()?;
        if value == entry["value"] {
            continue;
        }
        let current = later
            .iter()
            .rev()
            .filter(|r| r["ini"]["file"] == item["ini"]["file"])
            .flat_map(|r| r["summary"].as_array().into_iter().flatten())
            .find(|c| c["field"] == field);
        if !current.is_some_and(|c| c["value"] == value) {
            return Some("modified");
        }
        state = "overridden";
    }
    Some(state)
}

// Read alongside the receipts so a pending overlay edit and its owner are
// compared against one snapshot. Only portable values may leave this list.
pub(super) fn overview(
    launch: &Layers,
    performance: &Layers,
    reg: &ExecutableRegistration,
    cfg: &Value,
    environment: &ContainerConfig,
    key: &str,
    unique: bool,
) -> Vec<Value> {
    let mut rows = Vec::new();
    for field in [
        "renderer",
        "memory",
        "fps",
        "resolution",
        "scale",
        "queue",
        "latency",
        "scaling",
    ] {
        if !unique {
            break;
        }
        let is_launch = matches!(field, "renderer" | "memory");
        let stack = if is_launch { launch } else { performance };
        let (map, name) = location(is_launch, field, key).unwrap();
        let current = match field {
            "renderer" => json!(
                reg.launch_override
                    .as_ref()
                    .and_then(|o| o.graphics_backend)
            ),
            "memory" => json!(reg.launch_override.as_ref().and_then(|o| o.graphics_memory)),
            "fps" if cfg[map][name]["enabled"] == false => continue,
            _ => display(field, &cfg[map][name]),
        };
        let owner = stack
            .items
            .iter()
            .rev()
            .filter(|r| r["target"] == stack.target)
            .find_map(|r| {
                r["changes"]
                    .as_array()?
                    .iter()
                    .find(|c| c["field"] == field)
                    .map(|c| (r, c))
            });
        let mut row = json!({"field":field,"value":current});
        if current.is_null() {
            row["value"] = match field {
                "renderer" => json!(environment.graphics_backend),
                "memory" => json!(environment.graphics_memory),
                "fps" => json!(environment.max_frame_rate),
                "resolution" => json!(environment.display_resolution_limit),
                "latency" => json!(environment.low_latency_fullscreen),
                "queue" => json!(1),
                "scale" => json!(100),
                _ => Value::Null,
            };
            row["source"] = json!("default");
        } else {
            row["source"] = json!("program");
        }
        if let Some((r, c)) = owner {
            if current == display(field, &c["after"]) {
                row["source"] = json!("recipe");
                row["id"] = r["id"].clone();
            } else {
                row["source"] = json!("modified");
            }
        }
        rows.push(row);
    }
    rows
}
