import type { ContainerConfig, MacModifierKey, MacModifierKeyChoice } from '../bridge/types';
import { MAC_MODIFIER_KEYS } from '../bridge/types';
import { trText } from '../i18n';
import type { SettingsPanel } from './parts';
import { esc } from './uiKit';

/** What each Option and Command key of the Mac is to Windows. */
type Choice = Exclude<MacModifierKeyChoice, 'default'>;

/** What such a key is now. */
export function modifierNow(config: ContainerConfig, key: MacModifierKey, own = config[key]): Choice {
  if (own && own !== 'default') return own;
  // The default puts Windows' keys where a PC keyboard has them (core:
  // ContainerConfig::mac_modifier_keys): left Option Win, left Command Alt,
  // right Command Ctrl, right Option Alt.
  if (key.includes('option')) return config.mac_option_is_alt === false ? 'option' : key.includes('left') ? 'win' : 'alt';
  return config.mac_command_is_ctrl !== false && key.includes('right') ? 'ctrl' : 'alt';
}

const NAMES: Record<MacModifierKey, string> = {
  mac_left_option_key: '왼쪽 Option 키', mac_right_option_key: '오른쪽 Option 키',
  mac_left_command_key: '왼쪽 Command 키', mac_right_command_key: '오른쪽 Command 키',
};
const CHOICES: [Choice, string][] = [['alt', 'Alt'], ['ctrl', 'Ctrl'], ['win', 'Win'], ['option', 'Mac Option']];

export const keyboardPanel: SettingsPanel = (host) => ({
  draw: () => {
    const config = host.config();
    host.controls.innerHTML = `
      <p class="environment-settings-hint">${esc(trText('Keyboard layout changes apply the next time you open the Windows app or game.'))}</p>
      <div class="container-settings-grid" data-testid="modifier-keys">${MAC_MODIFIER_KEYS.map((key) => {
        const now = modifierNow(config, key);
        const choices = CHOICES.filter(([id]) => id !== 'option' || key.includes('option'));
        // Set elsewhere to something these names do not have: shown as it is.
        if (!choices.some(([id]) => id === now)) choices.push([now, now]);
        return `<div class="info-row"><span class="info-key">${esc(trText(NAMES[key]))}</span>
          <span class="info-val"><select class="detail-inline-select" data-km-modifier="${key}" aria-label="${esc(trText(NAMES[key]))}">
            ${choices.map(([id, label]) => `<option value="${id}"${id === now ? ' selected' : ''}>${esc(label)}</option>`).join('')}
          </select></span></div>`;
      }).join('')}</div>`;
    host.controls.querySelectorAll<HTMLSelectElement>('[data-km-modifier]').forEach((select) => select.addEventListener('change', () =>
      void host.save({ [select.dataset.kmModifier as MacModifierKey]: select.value as MacModifierKeyChoice }, 'Keyboard settings saved')));
  },
});
