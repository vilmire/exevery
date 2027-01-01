//! What the runtime's game controllers do: which control each control acts as,
//! stick and trigger response, and rumble strength. A control or stick may
//! also be a key or the mouse, as in a launcher's own windows.
//!
//! winebus applies it to every controller of the environment after SDL has
//! read it, so it does not depend on the controller's model, and reads the
//! file again when it changes, so a change is felt in a running game.

use super::*;

/// The controls, by the names the runtime's file uses.
pub const CONTROLS: [&str; 17] = [
    "a", "b", "x", "y", "back", "guide", "start", "ls", "rs", "lb", "rb", "up", "down", "left",
    "right", "lt", "rt",
];
/// The target of a control that does nothing.
pub const NO_CONTROL: &str = "none";

/// Each control is a separate recipe choice. Two layouts can share a button
/// without either one taking ownership of the other's stick settings.
pub(crate) const RECIPE_AXES: &[&str] = &[
    "left_deadzone",
    "right_deadzone",
    "trigger_deadzone",
    "left_curve",
    "right_curve",
    "left_mouse_speed",
    "right_mouse_speed",
    "rumble",
    "invert_left_y",
    "invert_right_y",
    "swap_sticks",
    "left_stick",
    "right_stick",
];

pub fn recipe_button(key: &str) -> bool {
    key != "guide" && CONTROLS.contains(&key)
}

pub fn recipe_controls(
    value: &serde_json::Value,
) -> anyhow::Result<std::collections::BTreeMap<String, serde_json::Value>> {
    use anyhow::{Context, ensure};
    use serde_json::{Value, json};
    let patch = match value.as_str() {
        Some("arrows" | "mouse") => json!({"left_stick":value}),
        Some("swap-ab") => json!({"buttons":{"a":"b","b":"a"}}),
        Some("rumble-off") => json!({"rumble":0}),
        _ => value.clone(),
    };
    let mut result = std::collections::BTreeMap::new();
    for (field, setting) in patch.as_object().context("Invalid controller recipe")? {
        if field == "buttons" {
            let buttons = setting.as_object().context("Invalid controller buttons")?;
            ensure!(!buttons.is_empty(), "Empty controller buttons");
            for (from, to) in buttons {
                ensure!(
                    recipe_button(from)
                        && to.as_str().is_some_and(|key| key != from
                            && (recipe_button(key)
                                || (desktop_target(key).is_some()
                                    && (matches!(
                                        key,
                                        "KC_BTN1"
                                            | "KC_BTN2"
                                            | "KC_BTN3"
                                            | "KC_WH_U"
                                            | "KC_WH_D"
                                            | "KC_UP"
                                            | "KC_DOWN"
                                            | "KC_LEFT"
                                            | "KC_RGHT"
                                            | "KC_SPC"
                                    ) || key
                                        .strip_prefix("KC_")
                                        .is_some_and(|s| s.len() == 1
                                            && s.as_bytes()[0].is_ascii_alphanumeric()))))),
                    "Invalid controller button mapping"
                );
                result.insert(from.clone(), to.clone());
            }
        } else {
            ensure!(
                RECIPE_AXES.contains(&field.as_str()),
                "Unsupported controller setting"
            );
            match field.as_str() {
                "left_stick" | "right_stick" => ensure!(
                    matches!(setting.as_str(), Some("wasd" | "mouse" | "arrows")),
                    "Invalid stick mode"
                ),
                "invert_left_y" | "invert_right_y" | "swap_sticks" => {
                    ensure!(setting.is_boolean(), "Invalid controller switch")
                }
                _ => ensure!(
                    matches!(setting,Value::Number(n) if n.is_u64()),
                    "Invalid controller level"
                ),
            }
            result.insert(field.clone(), setting.clone());
        }
    }
    ensure!(!result.is_empty(), "Empty controller recipe");
    Ok(result)
}

/// Names the layout file for winebus.
pub const LAYOUT_ENV: &str = "EXEVERY_GAMEPAD_LAYOUT";

/// The mouse, by QMK's names like the keys, and the code the runtime knows each
/// by: a button's virtual key, or the wheel's own.
pub const MOUSE_TARGETS: [(&str, u32); 7] = [
    ("KC_BTN1", 0x01),
    ("KC_BTN2", 0x02),
    ("KC_BTN3", 0x04),
    ("KC_BTN4", 0x05),
    ("KC_BTN5", 0x06),
    ("KC_WH_U", 0x100),
    ("KC_WH_D", 0x101),
];

/// The runtime's code and scan code of a key or mouse target.
pub fn desktop_target(name: &str) -> Option<(u32, u16)> {
    if let Some((_, code)) = MOUSE_TARGETS.iter().find(|(id, _)| *id == name) {
        return Some((*code, 0));
    }
    super::key_map::win_key(name).map(|key| (u32::from(key.vkey), key.scan))
}

/// What a stick does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StickMode {
    #[default]
    Stick,
    Mouse,
    Wasd,
    Arrows,
    /// The wheel up and down, and the left and right arrow keys, for a program
    /// that is worked with a mouse.
    Scroll,
}

impl StickMode {
    fn keys(self) -> Option<[&'static str; 4]> {
        match self {
            Self::Wasd => Some(["KC_W", "KC_S", "KC_A", "KC_D"]),
            Self::Arrows => Some(["KC_UP", "KC_DOWN", "KC_LEFT", "KC_RGHT"]),
            Self::Scroll => Some(["KC_WH_U", "KC_WH_D", "KC_LEFT", "KC_RGHT"]),
            Self::Stick | Self::Mouse => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControllerLayout {
    /// Control -> the Xbox control it acts as, a key (`KC_SPC`), a mouse
    /// button or wheel ([`MOUSE_TARGETS`]), or `none`. Controls left out act
    /// as themselves.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub buttons: BTreeMap<String, String>,
    /// Percent of the stick's travel that does nothing.
    pub left_deadzone: u32,
    pub right_deadzone: u32,
    /// Percent: 100 is linear, more is finer near the centre, less is quicker.
    pub left_curve: u32,
    pub right_curve: u32,
    pub invert_left_y: bool,
    pub invert_right_y: bool,
    pub swap_sticks: bool,
    pub left_stick: StickMode,
    pub right_stick: StickMode,
    /// Percent of the runtime's pointer speed, for a stick that is the mouse.
    pub left_mouse_speed: u32,
    pub right_mouse_speed: u32,
    pub trigger_deadzone: u32,
    /// Percent of the strength the game asks for.
    pub rumble: u32,
}

impl Default for ControllerLayout {
    fn default() -> Self {
        Self {
            buttons: BTreeMap::new(),
            left_deadzone: 0,
            right_deadzone: 0,
            left_curve: 100,
            right_curve: 100,
            invert_left_y: false,
            invert_right_y: false,
            swap_sticks: false,
            left_stick: StickMode::Stick,
            right_stick: StickMode::Stick,
            left_mouse_speed: 100,
            right_mouse_speed: 100,
            trigger_deadzone: 0,
            rumble: 100,
        }
    }
}

impl ControllerLayout {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Works a launcher's windows with a controller alone. What it has no use for
/// does nothing, so that a launcher that reads controllers itself does not act
/// on the same press twice; the guide button stays the launcher's own.
pub fn launcher_mouse_layout() -> ControllerLayout {
    let buttons = [
        ("a", "KC_BTN1"),
        ("b", "KC_ESC"),
        ("x", "KC_BTN2"),
        ("y", "KC_ENT"),
        ("up", "KC_UP"),
        ("down", "KC_DOWN"),
        ("left", "KC_LEFT"),
        ("right", "KC_RGHT"),
        ("lb", "KC_BTN4"),
        ("rb", "KC_BTN5"),
        ("lt", "KC_PGUP"),
        ("rt", "KC_PGDN"),
        ("start", "KC_TAB"),
        ("back", NO_CONTROL),
        ("ls", NO_CONTROL),
        ("rs", NO_CONTROL),
    ];
    ControllerLayout {
        buttons: buttons
            .map(|(from, to)| (from.to_string(), to.to_string()))
            .into(),
        left_stick: StickMode::Mouse,
        left_deadzone: 12,
        left_curve: 180,
        left_mouse_speed: 90,
        right_stick: StickMode::Scroll,
        right_deadzone: 15,
        ..Default::default()
    }
}

/// The programs whose windows are the launcher's in this environment: the
/// known ones, the ones launcher rules name, and the program the environment
/// opens when it is a launcher's.
pub(crate) fn launcher_programs(
    data_dir: &Path,
    inst_dir: &Path,
    config: &ContainerConfig,
) -> Vec<String> {
    let mut programs: Vec<String> = super::scan::LAUNCHER_HELPER_EXECUTABLES
        .iter()
        .map(|exe| exe.to_string())
        .chain(super::launcher_library::POLICY.windows.iter().cloned())
        .collect();
    programs.extend(
        super::launcher_rules::load(Some(data_dir))
            .iter()
            .map(|rule| rule.launcher_exe().to_ascii_lowercase()),
    );
    if config.game_launcher
        && let Ok(Some(store)) = read_registrations(inst_dir)
        && let Ok(primary) = store.primary_registration()
    {
        programs.extend(super::key_map::game_layout_key(&primary.path));
    }
    programs.sort();
    programs.dedup();
    programs
}

/// How PlayStation and Nintendo controllers look to Windows programs. Others
/// always look like an Xbox controller.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ControllerIdentity {
    /// An Xbox controller, which nearly every game knows.
    #[default]
    Xbox,
    /// The controller itself, for a game that supports it directly. The
    /// layout does not reach it then.
    Native,
}

impl ControllerIdentity {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim() {
            "xbox" => Ok(Self::Xbox),
            "native" => Ok(Self::Native),
            other => bail!("controllers appear as xbox or native, not {other:?}"),
        }
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// A program's name as the Mac driver keeps it.
pub fn mac_driver_program_name(exe: &str) -> String {
    exe.encode_utf16()
        .take(127)
        .map(|unit| match u8::try_from(unit) {
            Ok(byte) if byte.is_ascii() => char::from(byte),
            _ => '?',
        })
        .collect()
}

/// The file winebus reads, one setting per line: the environment's layout, then
/// under a `game` line each the ones that replace it for a program.
pub fn layout_conf_text(
    layout: &ControllerLayout,
    games: &BTreeMap<String, ControllerLayout>,
) -> String {
    let mut text = layout_lines(layout);
    for (exe, layout) in games {
        let name = mac_driver_program_name(exe);
        text.push_str(&format!("game {name}\n{}", layout_lines(layout)));
    }
    text
}

/// One layout's lines.
pub fn layout_lines(layout: &ControllerLayout) -> String {
    let mut text = String::new();
    for (from, to) in &layout.buttons {
        match desktop_target(to) {
            Some((code, scan)) => text.push_str(&format!("key {from} {code:x}:{scan:x}\n")),
            None => text.push_str(&format!("button {from} {to}\n")),
        }
    }
    for (stick, mode, speed) in [
        ("left", layout.left_stick, layout.left_mouse_speed),
        ("right", layout.right_stick, layout.right_mouse_speed),
    ] {
        if mode == StickMode::Mouse {
            text.push_str(&format!("stick {stick} mouse {speed}\n"));
        } else if let Some(keys) = mode.keys() {
            text.push_str(&format!("stick {stick} keys"));
            for (code, scan) in keys.into_iter().filter_map(desktop_target) {
                text.push_str(&format!(" {code:x}:{scan:x}"));
            }
            text.push('\n');
        }
    }
    text.push_str(&format!(
        "deadzone {} {}\ncurve {} {}\ninvert_y {} {}\nswap_sticks {}\ntrigger_deadzone {}\nrumble {}\n",
        layout.left_deadzone,
        layout.right_deadzone,
        layout.left_curve,
        layout.right_curve,
        u8::from(layout.invert_left_y),
        u8::from(layout.invert_right_y),
        u8::from(layout.swap_sticks),
        layout.trigger_deadzone,
        layout.rumble,
    ));
    text
}

pub fn layout_conf_path(prefix_dir: &Path) -> PathBuf {
    prefix_dir
        .join(".exevery-runtime-links")
        .join("controller-layout.conf")
}

/// The environment whose controllers are set up.
pub struct ControllerTarget<'a> {
    pub data_dir: &'a Path,
    pub inst_dir: &'a Path,
    pub prefix_dir: &'a Path,
    pub config: &'a ContainerConfig,
}

/// Writes how controllers act in the environment, for the next launch and for
/// what runs in it now. Controllers are passed on as they are, except in a
/// launcher's own windows, where they are the mouse if the user wants it.
pub(crate) fn write_conf(target: &ControllerTarget) -> Result<PathBuf> {
    let text = match crate::edition::controller_conf(target)? {
        Some(text) => text,
        None => {
            let mouse = target.config.launcher_controller_mouse;
            let launchers = mouse
                .then(|| launcher_programs(target.data_dir, target.inst_dir, target.config))
                .unwrap_or_default();
            layout_conf_text(
                &Default::default(),
                &launchers
                    .into_iter()
                    .map(|exe| (exe, launcher_mouse_layout()))
                    .collect(),
            )
        }
    };
    let path = layout_conf_path(target.prefix_dir);
    write_if_changed(&path, &text)?;
    Ok(path)
}

/// The file's path for the launch environment, with the file there: a launch
/// has written it, but another caller may not have.
pub(super) fn conf_for_launch(prefix_dir: &Path) -> Result<PathBuf> {
    let path = layout_conf_path(prefix_dir);
    if !path.is_file() {
        write_if_changed(
            &path,
            &layout_conf_text(&Default::default(), &Default::default()),
        )?;
    }
    Ok(path)
}

/// Replaces the file whole, as winebus may be reading it. Unchanged text is
/// left alone.
fn write_if_changed(path: &Path, text: &str) -> Result<()> {
    if fs::read_to_string(path).ok().as_deref() != Some(text) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("conf.exevery-tmp");
        fs::write(&tmp, text)?;
        fs::rename(&tmp, path)?;
    }
    Ok(())
}
