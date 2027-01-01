use anyhow::{Result, bail};
use mlua::{Lua, LuaOptions, StdLib, Value, VmState, chunk::ChunkMode};
use std::cell::Cell;

#[derive(Default)]
pub(crate) struct Facts {
    pub host_exit_code: Option<i32>,
    pub raw: bool,
    pub crash_observed: bool,
    pub matching_programs: bool,
    pub use_client: bool,
    pub client_changed: bool,
    pub clients_present: bool,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Decision {
    Wait,
    Finish,
    Fail,
}

/// A frozen, isolated decision. No clock, environment, filesystem or command API.
pub(crate) fn decide(rule: Option<&str>, facts: &Facts) -> Result<Decision> {
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default())?;
    lua.set_memory_limit(2 * 1024 * 1024)?;
    lua.sandbox(true)?;
    let budget = Cell::new(0);
    lua.set_interrupt(move |_| {
        budget.set(budget.get() + 1);
        if budget.get() > 1000 {
            return Err(mlua::Error::runtime("outcome instruction limit"));
        }
        Ok(VmState::Continue)
    });
    let event = lua.create_table()?;
    event.set("raw", facts.raw)?;
    event.set("hostExitCode", facts.host_exit_code)?;
    if facts.raw {
        event.set("crashObserved", facts.crash_observed)?;
    } else {
        event.set("matchingPrograms", facts.matching_programs)?;
        event.set("useClient", facts.use_client)?;
        event.set("clientChanged", facts.client_changed)?;
        event.set("clientsPresent", facts.clients_present)?;
    }
    event.set_readonly(true);
    let env = lua.create_table()?;
    env.set("event", event)?;
    env.set_readonly(true);
    let value = lua
        .load(rule.unwrap_or(include_str!("installer_outcome.luau")))
        .set_mode(ChunkMode::Text)
        .set_name("installation outcome")
        .set_environment(env)
        .eval::<Value>()?;
    let Value::String(result) = value else {
        bail!("expected installation outcome")
    };
    match result.to_str()?.as_ref() {
        "wait" if !facts.raw => Ok(Decision::Wait),
        "finish" => Ok(Decision::Finish),
        "fail" => Ok(Decision::Fail),
        _ => bail!("unknown installation outcome"),
    }
}
