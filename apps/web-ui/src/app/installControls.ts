// Library, progress popup and setup wizard all control the same installation.
export const installControls = [
  '[data-install-action]', '[data-wizard-finish-install]', '[data-wizard-cancel-install]',
].join(',');

export const installActions = [
  installControls, '[data-action=container-dotnet-install]', '[data-installer-start]', '[data-wizard-action="start-install"]',
  '[data-wizard-action="install-launcher"]', '[data-wizard-action="register-start"]',
  '[data-wizard-action="register-launch"]', '[data-wizard-action="open-completed"]',
].join(',');
