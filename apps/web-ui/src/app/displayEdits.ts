import type { AppInstance, ContainerConfig, ExecutableRegistration } from '../bridge/types';
import { MAC_READINGS, STATS_OVERLAY_ITEMS } from '../bridge/types';
import { gameConfigKey, gameSetting } from './gameExe';
import type { SettingsPatch } from './parts';

/** Store the inverse of one control, never a copy of the environment. */
export function displayEdit(instance: AppInstance, cfg: ContainerConfig, patch: SettingsPatch, registration?: ExecutableRegistration): { patch: SettingsPatch; undo?: SettingsPatch } | undefined {
  const key = patch.game_display_limit_game ?? patch.game_render_scale_game ?? patch.game_d3d11_frame_latency_game
    ?? patch.game_low_latency_fullscreen_game ?? patch.game_picture_scaling_game ?? patch.game_performance_game;
  const exe = key && gameConfigKey(key);
  const owner = registration ?? (exe ? instance.registrations?.find(r => gameConfigKey(r.path) === exe) : undefined);
  const identity = {
    created_at: instance.created_at, registration_id: owner?.id,
    registrations_revision: instance.registrations_revision,
    registration_count: owner ? undefined : instance.registrations?.length ?? 0,
  };
  type Value = string | number | boolean | boolean[] | string[];
  const change = (before: Value, after: Value, inverse: SettingsPatch, inherit?: boolean) => ({
    patch: { ...patch, display_guard: { ...identity, expected: before } },
    undo: { ...inverse, display_guard: { ...identity, expected: after, inherit_temporal: inherit } },
  });
  if (patch.metalfx !== undefined) {
    const inherited = cfg.metalfx_temporal_inherited || cfg.metalfx_temporal === undefined;
    const old = cfg.metalfx_temporal ?? cfg.metalfx;
    return change([cfg.metalfx, old], [patch.metalfx, patch.metalfx_temporal ?? patch.metalfx],
      { metalfx: cfg.metalfx, metalfx_temporal: inherited ? undefined : old }, inherited);
  }
  if (patch.metalfx_scale) {
    const old = cfg.metalfx_scale ?? '1.5';
    return change(old, patch.metalfx_scale, { metalfx_scale: old });
  }
  if (patch.metalfx_sharpening) {
    const old = cfg.metalfx_sharpening ?? 'low';
    return change(old, patch.metalfx_sharpening, { metalfx_sharpening: old });
  }
  if (patch.display_modes) {
    const old = [...(cfg.display_modes ?? [])];
    return change(old, patch.display_modes, { display_modes: old });
  }
  if (patch.display_resolution_limit) {
    const old = cfg.display_resolution_limit ?? 'native';
    return change(old, patch.display_resolution_limit, { display_resolution_limit: old });
  }
  if (patch.low_latency_fullscreen !== undefined) {
    const old = cfg.low_latency_fullscreen_inherited ? 'default' : cfg.low_latency_fullscreen ?? true;
    return change(old, patch.low_latency_fullscreen, { low_latency_fullscreen: old });
  }
  if (patch.mouselook_enabled !== undefined && patch.mouselook_always !== undefined) {
    const enabled = cfg.mouselook_enabled ?? true;
    const always = cfg.mouselook_always ?? false;
    return change([enabled, always], [patch.mouselook_enabled, patch.mouselook_always],
      { mouselook_enabled: enabled, mouselook_always: always });
  }
  if (patch.stats_overlay_item_changes) {
    const sensor = MAC_READINGS.find(id => patch.stats_overlay_item_changes?.[id]);
    if (sensor && Object.keys(patch.stats_overlay_item_changes).length === 1) {
      const checked = !!((cfg.stats_overlay_mac_readings ?? 0) & (1 << MAC_READINGS.indexOf(sensor)));
      return change(checked, patch.stats_overlay_item_changes[sensor] === 'on',
        { stats_overlay_item_changes: { [sensor]: checked ? 'on' : 'off' }, stats_overlay_allow_empty: true });
    }
    const item = STATS_OVERLAY_ITEMS.find(id => patch.stats_overlay_item_changes?.[id]);
    if (!item || Object.keys(patch.stats_overlay_item_changes).length !== 1) return;
    const checked = (cfg.stats_overlay_items ?? STATS_OVERLAY_ITEMS).includes(item);
    return change(checked, patch.stats_overlay_item_changes[item] === 'on',
      { stats_overlay_item_changes: { [item]: checked ? 'on' : 'off' }, stats_overlay_allow_empty: true });
  }
  if (patch.stats_overlay) {
    const old = cfg.stats_overlay ?? 'hidden';
    return change(old, patch.stats_overlay, { stats_overlay: old });
  }
  const defaults = {
    game_mode: true, retina_mode: false, close_launcher_after: 0,
    shader_memory_limit: 'all', high_dpi: true, metal_hud: false, max_frame_rate: 0, frame_generation: 0,
    stats_overlay_position: 'top-left', stats_overlay_background: 80, stats_overlay_size: 'medium',
    stats_overlay_shortcut: 'control+option+o', classic_aspect_ratio: '4:3', classic_window_mode: 'windowed',
    classic_screen_filter: 'sharp', ddraw_wrapper: 'auto',
  } as const satisfies SettingsPatch;
  for (const field of Object.keys(defaults) as (keyof typeof defaults)[]) {
    const next = patch[field];
    if (next === undefined) continue;
    const old = cfg[field] ?? defaults[field];
    return change(old, next, { [field]: old });
  }
  if (!exe) return;
  if (patch.game_display_limit) {
    const old = gameSetting(cfg.game_display_limits, exe) ?? 'default';
    return change(old, patch.game_display_limit, { game_display_limit_game: exe, game_display_limit: old });
  }
  if (patch.game_render_scale) {
    const old = gameSetting(cfg.game_render_scales, exe) ?? 'default';
    return change(old, patch.game_render_scale, { game_render_scale_game: exe, game_render_scale: old });
  }
  if (patch.game_d3d11_frame_latency) {
    const old = gameSetting(cfg.game_d3d11_frame_latencies, exe) === 2 ? 2 : 1;
    return change(old, patch.game_d3d11_frame_latency, { game_d3d11_frame_latency_game: exe, game_d3d11_frame_latency: old });
  }
  if (patch.game_low_latency_fullscreen) {
    const old = gameSetting(cfg.low_latency_fullscreen_games, exe);
    const value = patch.game_low_latency_fullscreen;
    return change(old ?? 'default', value === 'default' ? value : value === 'on',
      { game_low_latency_fullscreen_game: exe, game_low_latency_fullscreen: old === undefined ? 'default' : old ? 'on' : 'off' });
  }
  if (patch.game_picture_scaling) {
    const old = gameSetting(cfg.picture_scaling_games, exe) ?? 'default';
    return change(old, patch.game_picture_scaling, { game_picture_scaling_game: exe, game_picture_scaling: old });
  }
  return { patch: { ...patch, display_guard: identity }, undo: undefined };
}
