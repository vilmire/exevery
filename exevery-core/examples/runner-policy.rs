//! Print the Swift projection of the bundled Luau runner policy.
use mlua::{Lua, LuaSerdeExt};

fn main() -> mlua::Result<()> {
    let lua = Lua::new();
    lua.sandbox(true)?;
    let data = lua
        .load(include_str!("../src/container/runner_policy.luau"))
        .eval()?;
    let fields: std::collections::BTreeMap<String, serde_json::Value> = lua.from_value(data)?;
    println!("// Generated from runner_policy.luau with cargo run --example runner-policy.");
    println!("enum RunnerPolicy {{");
    for (name, value) in fields {
        println!("    static let {name} = {value}");
    }
    println!("}}");
    Ok(())
}
