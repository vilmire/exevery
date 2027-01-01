/**
 * When the launcher is closed after a game it started has come up
 * (`close_launcher_after`, seconds; core takes 0 or 10 to 3600, the runner waits at least 60).
 */
const CHOICES: ReadonlyArray<{ seconds: number; label: string }> = [
  { seconds: 0, label: '닫지 않음' },
  { seconds: 60, label: '1분 뒤' },
  { seconds: 180, label: '3분 뒤' },
];

/** The choices with the stored one selected; a value set elsewhere shows as the nearest one. */
export function closeLauncherChoices(raw: unknown): Array<{ seconds: number; label: string; selected: boolean }> {
  const stored = typeof raw === 'number' && raw > 0 ? raw : 0;
  const nearest = stored === 0 ? CHOICES[0] : CHOICES.slice(1).reduce((best, choice) =>
    Math.abs(choice.seconds - stored) < Math.abs(best.seconds - stored) ? choice : best);
  return CHOICES.map((choice) => ({ ...choice, selected: choice === nearest }));
}
