//! The card reads a snapshot, and writes only the choices the user changed.
//! A stale snapshot must never undo a newer setting or erase a custom value.
use super::config::{ContainerConfig, GraphicsMemory, adopt_game_key, performance_exe};
use super::controller::ControllerIdentity;
use std::fmt::Write;

pub(super) fn snapshot(c: &ContainerConfig) -> String {
    let mut text = String::new();
    let word = |on| if on { "on" } else { "off" };
    let mouse = if c.mouselook_always {
        "always"
    } else if c.mouselook_enabled {
        "auto"
    } else {
        "off"
    };
    for (key, value) in [
        ("mode", word(c.game_mode_enabled)),
        ("dpi", word(c.high_dpi)),
        ("mouse", mouse),
        ("map", word(c.map_controllers)),
        (
            "pad",
            if c.controller_identity == ControllerIdentity::Native {
                "native"
            } else {
                "xbox"
            },
        ),
        ("launcher_mouse", word(c.launcher_controller_mouse)),
        ("wrapper", c.ddraw_wrapper.as_str()),
        (
            "window",
            match c.classic_window_mode.as_str() {
                "windowed_2x" => "windowed",
                "fullscreen" => "fullscreen_window",
                other => other,
            },
        ),
        ("aspect", &c.classic_aspect_ratio),
        ("filter", &c.classic_screen_filter),
        ("shortcut", &c.stats_overlay_shortcut),
        ("shader", &c.shader_memory_limit),
        ("memory", &String::from(c.graphics_memory)),
        ("limit", &c.max_frame_rate.to_string()),
    ] {
        if !value.contains(['\r', '\n']) {
            let _ = writeln!(text, "pref_{key}={value}");
        }
    }
    // Use the same exclusions as the profile command without another list in the renderer.
    for exe in super::scan::LAUNCHER_HELPER_EXECUTABLES.iter() {
        let _ = writeln!(text, "pref_no_profile={exe}");
    }
    for (exe, enabled) in &c.low_latency_fullscreen_games {
        if valid_name(exe) {
            let _ = writeln!(text, "pref_latency={}:{exe}", word(*enabled));
        }
    }
    for (exe, mode) in &c.picture_scaling_games {
        if valid_name(exe) && super::picture_scaling::CHOICES.contains(&mode.as_str()) {
            let _ = writeln!(text, "pref_picture={mode}:{exe}");
        }
    }
    for (exe, percent) in &c.game_render_scales {
        if valid_name(exe) {
            let _ = writeln!(text, "pref_scale={percent}:{exe}");
        }
    }
    for (exe, depth) in &c.game_d3d11_frame_latencies {
        if valid_name(exe) {
            let _ = writeln!(text, "pref_queue={depth}:{exe}");
        }
    }
    for (exe, profile) in &c.game_performance_profiles {
        if profile.enabled
            && performance_exe(exe)
            && profile.executable.eq_ignore_ascii_case(exe)
            && let Some(n) = profile.fps.filter(|n| super::frame_pace::is_choice(*n))
        {
            let _ = writeln!(text, "pref_fps={n}:{exe}\nprogram_graph_target={n}:{exe}");
        }
    }
    text
}

fn valid_name(name: &str) -> bool {
    name.len() > 4
        && name.len() <= 255
        && name.trim() == name
        && name.to_ascii_lowercase().ends_with(".exe")
        && !name
            .chars()
            .any(|ch| ch.is_control() || r#"\/:*?"<>|="#.contains(ch))
}

/// Do not accept paths, arbitrary command names or unrelated launcher options
/// from a file that a Windows application may also write.
pub(super) fn import(c: &mut ContainerConfig, text: &str) -> bool {
    let mut edits = text
        .lines()
        .filter_map(|line| line.strip_prefix("edit_")?.split_once('='))
        .peekable();
    if edits.peek().is_none() {
        return false;
    }
    let before = c.clone();
    for (key, value) in edits {
        let on = value == "on";
        let toggle = on || value == "off";
        match key {
            "mode" if toggle => c.game_mode_enabled = on,
            "dpi" if toggle => c.high_dpi = on,
            "map" if toggle => c.map_controllers = on,
            "launcher_mouse" if toggle => c.launcher_controller_mouse = on,
            "mouse" if matches!(value, "off" | "auto" | "always") => {
                c.mouselook_always = value == "always";
                c.mouselook_enabled = value != "off";
            }
            "pad" => {
                if let Ok(v) = ControllerIdentity::parse(value) {
                    c.controller_identity = v;
                }
            }
            "shortcut" if super::config::is_valid_stats_overlay_shortcut(value) => {
                c.stats_overlay_shortcut = value.into()
            }
            "wrapper" if matches!(value, "auto" | "on" | "off") => c.ddraw_wrapper = value.into(),
            "window"
                if matches!(
                    value,
                    "windowed" | "windowed_1x" | "windowed_2x" | "fullscreen_window" | "fullscreen"
                ) =>
            {
                c.classic_window_mode = value.into()
            }
            "aspect" if matches!(value, "4:3" | "stretch" | "integer") => {
                c.classic_aspect_ratio = value.into()
            }
            "filter" if matches!(value, "sharp" | "smooth" | "fsr" | "xbr" | "crt") => {
                c.classic_screen_filter = value.into()
            }
            "memory" if matches!(value, "auto" | "less" | "more") => {
                if let Ok(v) = GraphicsMemory::parse(value) {
                    c.graphics_memory = v;
                }
            }
            "shader" if matches!(value, "all" | "first" | "256" | "512" | "1024" | "2048") => {
                c.shader_memory_limit = value.into()
            }
            "limit" => {
                if let Ok(n) = value.parse()
                    && super::frame_pace::is_choice(n)
                {
                    c.max_frame_rate = n;
                }
            }
            _ => {
                let Some((v, name)) = value.split_once(':') else {
                    continue;
                };
                if !valid_name(name) {
                    continue;
                }
                let exe = name.to_ascii_lowercase();
                match key {
                    "latency" if matches!(v, "on" | "off" | "default") => {
                        adopt_game_key(&mut c.low_latency_fullscreen_games, &exe);
                        if v == "default" {
                            c.low_latency_fullscreen_games.remove(&exe);
                        } else {
                            c.low_latency_fullscreen_games.insert(exe, v == "on");
                        }
                    }
                    "picture" if v == "default" => {
                        adopt_game_key(&mut c.picture_scaling_games, &exe);
                        c.picture_scaling_games.remove(&exe);
                    }
                    "picture" if super::picture_scaling::CHOICES.contains(&v) => {
                        adopt_game_key(&mut c.picture_scaling_games, &exe);
                        c.picture_scaling_games.insert(exe, v.into());
                    }
                    "reset" if v == "profile" && performance_exe(name) => {
                        adopt_game_key(&mut c.game_performance_profiles, &exe);
                        adopt_game_key(&mut c.game_render_scales, &exe);
                        adopt_game_key(&mut c.game_d3d11_frame_latencies, &exe);
                        // The card removes its display entry at reset. A subsequent
                        // explicit resolution in the same file must still win.
                        c.game_performance_profiles.remove(&exe);
                        c.game_render_scales.remove(&exe);
                        c.game_d3d11_frame_latencies.remove(&exe);
                    }
                    "fps"
                        if v == "default" || v.parse().is_ok_and(super::frame_pace::is_choice) =>
                    {
                        let _ = super::commands::update_game_performance(c, &format!("{name}={v}"));
                    }
                    "scale" if v == "default" => {
                        adopt_game_key(&mut c.game_render_scales, &exe);
                        c.game_render_scales.remove(&exe);
                    }
                    "scale" => {
                        if let Ok(n) = v.parse()
                            && super::config::is_game_render_scale(n)
                        {
                            adopt_game_key(&mut c.game_render_scales, &exe);
                            c.game_render_scales.insert(exe, n);
                        }
                    }
                    "queue" if v == "1" => {
                        adopt_game_key(&mut c.game_d3d11_frame_latencies, &exe);
                        c.game_d3d11_frame_latencies.remove(&exe);
                    }
                    "queue" if v == "2" => {
                        adopt_game_key(&mut c.game_d3d11_frame_latencies, &exe);
                        c.game_d3d11_frame_latencies.insert(exe, 2);
                    }
                    _ => {}
                }
            }
        }
    }
    before != *c
}
