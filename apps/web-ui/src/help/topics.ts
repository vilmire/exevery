/**
 * What Exevery can do and how: the one source of the Help page (app/helpPage.ts), the cards after
 * the first game and after an update (app/discover.ts) and the Markdown in docs/user-guide/.
 * Every sentence is an English phrase of i18n/phrasesHelp.ts.
 *
 * In a sentence:
 * - `[[Displays]]` is a name on screen, shown as the app shows it in the reader's language. The
 *   key is a phrase, or a place in the catalog such as `nav.library`.
 * - A name in braces is a shortcut (help/shortcuts.ts), if there is one. A line that names one that is off says so instead.
 * - `{a}` … `{ls}`: a button, by the name printed on the connected controller.
 *
 * After changing a text, update i18n/phrasesHelp.ts and docs/user-guide/, which hold the same texts.
 */
export type HelpShortcut = string;
export type HelpPicture =
  /** Buttons, or the name of a shortcut whose buttons they are. */
  | { pad: readonly string[] | string }
  | { drawing: string };
/** Where the button goes (app/helpPlaces.ts). */
export type HelpPlace =
  | 'launchers' | 'drives' | 'diagnostics' | 'recipes'
  | 'display' | 'keyboard' | 'controller'
  | `settings:${string}` | (string & {});

export interface HelpTopic {
  id: string;
  title: string;
  /** One or two sentences: what it is for. */
  what: string;
  /** In this order. */
  steps?: readonly string[];
  /** In any order. */
  points?: readonly string[];
  notes?: readonly string[];
  shortcuts?: readonly HelpShortcut[];
  picture: HelpPicture;
  go: { place: HelpPlace; label: string };
  /** Topics to read next. */
  also?: readonly string[];
}
export interface HelpGroup { id: string; title: string; topics: readonly HelpTopic[] }

export const HELP_GROUPS: HelpGroup[] = [
  { id: 'start', title: 'Getting started', topics: [
    {
      id: 'first-game',
      title: 'Your first game',
      what: 'Exevery runs Windows games on your Mac without Windows. This is the way to the first one.',
      steps: [
        'In the [[nav.library]], click [[Install]] to get the Windows runtime. It is downloaded once, about 300 MB.',
        'Install the Windows launcher for your game.',
        'Sign in to the launcher and install a game there, as on a PC.',
        'The game appears in your library. Start it from its tile.',
      ],
      notes: [
        'The first start of a game can take longer than later ones.',
      ],
      picture: { drawing: 'library' },
      go: { place: 'launchers', label: 'Choose a launcher' },
      also: ['launchers', 'picture', 'trouble'],
    },
    {
      id: 'launchers',
      title: 'Launchers and other Windows apps',
      what: 'You can add a launcher or app using a recipe or its Windows installer.',
      steps: [
        'For a launcher Exevery knows, open [[Ready-made apps]] and follow the steps there.',
        'For anything else, click [[+ Add Windows app]] and choose an installer (.exe or .msi), or the folder of an app that needs no installation.',
        'To run a program once without adding it, use [[Run .exe…]].',
      ],
      notes: [
        'Each app you add gets its own Windows environment with its own settings.',
        'Not every Windows app or game runs.',
      ],
      picture: { drawing: 'launchers' },
      go: { place: 'launchers', label: 'Choose a launcher' },
      also: ['recipes', 'drives'],
    },
    {
      id: 'drives',
      title: 'Games on an external drive',
      what: 'Games take a lot of space. Windows environments, with the games in them, can live on an external drive.',
      steps: [
        'Connect the drive and open [[nav.system]] → [[드라이브 및 폴더]] → [[드라이브 및 라이브러리 관리…]].',
        'Set up the drive. On an exFAT or FAT drive Exevery first asks to create one large file, “Exevery Storage”, that holds the environments.',
        'When you install an app, choose that drive as its place.',
      ],
      notes: [
        'Before you unplug the drive, disconnect it in Exevery and then eject it in the Finder.',
        'You can also show a Mac folder to Windows as a drive, for example E:.',
      ],
      picture: { drawing: 'drive' },
      go: { place: 'drives', label: 'Open drive settings' },
      also: ['launchers'],
    },
  ] },
  { id: 'play', title: 'While you play', topics: [
    {
      id: 'full-screen',
      title: 'Full screen and window',
      what: 'Switch a game between full screen and a window without opening its settings.',
      steps: [
        'Press Option + Return. For the game this is Alt + Enter.',
        'Or click the green button of the game’s window.',
        'If nothing changes, choose the display mode in the game’s own settings.',
      ],
      notes: ['If the pointer leaves the game while you look around, set [[커서 가두기]] to [[항상]].'],
      picture: { drawing: 'window' },
      go: { place: 'display', label: 'Open display settings' },
      also: ['picture', 'displays', 'keyboard'],
    },
    {
      id: 'displays',
      title: 'Play on a TV or second display',
      what: 'Connect a TV and choose what opens there. The rest of your Mac stays where it is.',
      steps: [
        'Connect the display. Nothing moves by itself.',
        'Start a game. Exevery asks where to open it.',
        'To switch later, click the display button in the top bar.',
        'To stop being asked, choose [[Always]] or [[Never]] for that display in the settings.',
      ],
      notes: [
        'A full-screen game goes to the display you choose, also while it is running.',
        'If the display is disconnected, the game continues on the Mac’s own display.',
        'When that display is back, Exevery offers to continue there. The game does not move by itself.',
      ],
      picture: { drawing: 'displays' },
      go: { place: 'settings:display-settings', label: 'Open display list' },
      also: ['full-screen', 'picture'],
    },
  ] },
  { id: 'input', title: 'Controller and keyboard', topics: [
    {
      id: 'controller',
      title: 'Set up your controller',
      what: 'Connect an Xbox, PlayStation or Nintendo controller to your Mac by cable or Bluetooth. No setup is needed for games that support controllers.',
      steps: [
        'Open [[Controller settings]] for an app. Press a button, and it lights up in the picture.',
        'For a PlayStation or Nintendo controller, choose below the picture how games see it.',
        'To use a launcher without a mouse, turn on [[Use the controller as a mouse in the launcher]] there.',
      ],
      picture: { pad: [] },
      go: { place: 'controller', label: 'Open controller settings' },
      also: ['keyboard', 'displays'],
    },
    {
      id: 'keyboard',
      title: 'Option, Command and other languages',
      what: 'Windows games expect Ctrl and Alt. On your Mac, Command is Ctrl and Option is Alt.',
      steps: [
        'Open [[Keyboard layout]] for an app to choose what each Option and Command key is.',
        'Open the app again. The change applies from the next start.',
      ],
      notes: ['To type Korean, Japanese or another language, switch the input source of your Mac as in any other app.'],
      picture: { drawing: 'keys' },
      go: { place: 'keyboard', label: 'Open keyboard settings' },
      also: ['full-screen', 'controller'],
    },
  ] },
  { id: 'settings', title: 'Settings that help', topics: [
    {
      id: 'picture',
      title: 'Picture and speed',
      what: 'What to try when a game is slow or does not look right. Change one thing at a time.',
      points: [
        '[[게임 해상도]]: lower it when a game is slow. The picture gets a little softer.',
        '[[MetalFX 업스케일링]]: makes a game with a lower resolution sharper again.',
        '[[프레임 생성]]: smoother movement from in-between frames, but the controls answer later. For slow-paced games.',
        '[[프레임 제한]]: follows the game. You can set your own limit, or choose [[제한 없음]] to lift the game’s limit and its vertical sync.',
        '[[저지연 전체 화면]]: a quicker response in full screen from 55 FPS, on the Mac’s built-in 60 Hz display with no other display connected.',
        '[[community.renderer]]: leave it on automatic. Change it only when a game draws wrongly.',
      ],
      picture: { drawing: 'speed' },
      go: { place: 'display', label: 'Open display settings' },
      also: ['full-screen', 'trouble'],
    },
    {
      id: 'background',
      title: 'Background pictures',
      what: 'Each game and app can have its own picture behind its details.',
      steps: [
        'In the library, click a game and then [[Background]].',
        'Choose one of its pictures, or click [[Choose a picture…]] for one of your own.',
        'Drag the picture to move it, and use [[Darker]] if it is too bright.',
      ],
      notes: [
        '[[Reset background]] brings back the picture that was there first.',
        'To have no pictures behind the details in the window, turn off [[Show pictures behind the details of games and apps]] in the settings.',
      ],
      picture: { drawing: 'background' },
      go: { place: 'settings:library-art-settings', label: 'Show the setting' },
      also: ['first-game'],
    },
    {
      id: 'recipes',
      title: 'Recipes',
      what: 'An installation recipe is a Luau script that sets up a Windows app.',
      steps: [
        'Download an .evrcp file and double-click it in Finder.',
        'Choose a recipe, then click [[Use this recipe]].',
        'Choose the installer if you are asked for one. Nothing changes until you confirm the installation.',
        'To write your own script, click [[New recipe]].',
      ],
      notes: [
        'A recipe from someone else was not checked by Exevery. Read what it does before you use it.',
        'For Steam games there is a second list: turn on [[community.settingsToggle]] in [[nav.system]] → [[런처]]. Nothing changes until you apply it.',
      ],
      picture: { drawing: 'recipe' },
      go: { place: 'recipes', label: 'Open Recipes' },
      also: ['launchers'],
    },
  ] },
  { id: 'help', title: 'Help and privacy', topics: [
    {
      id: 'trouble',
      title: 'When a game does not start',
      what: 'Try these in order, from the easiest to the last.',
      steps: [
        'Give the first start some time. It can take longer than later ones.',
        'Press ⌥⇧⌘Esc to quit every Windows program, then open the game again.',
        'Open its launcher and let it finish updating the game.',
        'If the picture is black or wrong, choose another [[community.renderer]] in the game’s settings.',
        'If it worked before, restore an earlier state under [[snapshots.title]] in the app’s details. Installed games stay, but saves in that Windows environment go back too.',
        'Still nothing? Open the diagnostic log. Its last lines often say why.',
      ],
      picture: { drawing: 'repair' },
      go: { place: 'diagnostics', label: 'Open the diagnostic log' },
      also: ['picture', 'privacy'],
    },
    {
      id: 'privacy',
      title: 'What leaves your Mac',
      what: 'Exevery uses only game images stored on this Mac.',
      points: [
        'Exevery downloads the Windows runtime and launchers when you need them.',
        'There is no account, and no usage data or crash reports are sent.',
        'Logs stay on this Mac.',
      ],
      picture: { drawing: 'privacy' },
      go: { place: 'diagnostics', label: 'Open the diagnostic log' },
      also: ['trouble'],
    },
  ] },
];

export const HELP_TOPICS: HelpTopic[] = HELP_GROUPS.flatMap((group) => group.topics);
/** Another Help page in place of this one, for an app that is built on this one and does more. */
export function setHelp(groups: readonly HelpGroup[], discover: readonly string[], news: typeof WHATS_NEW): void {
  HELP_GROUPS.splice(0, HELP_GROUPS.length, ...groups);
  HELP_TOPICS.splice(0, HELP_TOPICS.length, ...groups.flatMap((group) => group.topics));
  DISCOVER_TOPICS.splice(0, DISCOVER_TOPICS.length, ...discover);
  Object.assign(WHATS_NEW, news);
}
/** Adds a note to a topic, for a screen that is not part of this app. */
export function addHelpNote(id: string, note: string): void {
  const topic = HELP_TOPICS.find((known) => known.id === id);
  if (topic) topic.notes = [...(topic.notes ?? []), note];
}
export const helpTopic = (id: string | undefined): HelpTopic | undefined => HELP_TOPICS.find((topic) => topic.id === id);

/** After the first game: what most people do not find by themselves. */
export const DISCOVER_TOPICS: string[] = ['displays', 'picture', 'background', 'controller'];

/**
 * Shown once after the update that brought them. A release with something to say gets a new `id`
 * and its own lines, each leading to a topic.
 */
export const WHATS_NEW: { id: string; lines: readonly { text: string; topic: string }[] } = {
  id: '2026-12',
  lines: [
    { text: 'Help: short answers with pictures, always in the top bar.', topic: 'first-game' },
    { text: 'Recipes have a page of their own: read, write and share how an app is set up.', topic: 'recipes' },
    { text: 'Give each game a background picture of your own.', topic: 'background' },
    { text: 'Games can open on a TV or second display.', topic: 'displays' },
    { text: 'Set a frame rate limit for any game, old or new, or lift it.', topic: 'picture' },
    { text: 'Option + Return switches a game between full screen and a window.', topic: 'full-screen' },
  ],
};
/** The page's own words; the rest of its copy is above. */
export const OFF_LINE = 'This shortcut is turned off. You can set it in [[nav.system]] → [[Shortcuts]].';
