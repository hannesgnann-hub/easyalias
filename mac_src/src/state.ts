import { emptyForm } from "./constants";
import type {
  SyncStatus,
  AliasEntry,
  AliasFilter,
  AliasForm,
  AppSettings,
  AppState,
  AppView,
  Automation,
  AutomationFilter,
  AutomationRunState,
  AutomationTrashEntry,
  BackupDialogMode,
  SunLocationSetting,
  SunRegionOption,
  TimedAutomation,
  TerminalApp,
  TrashEntry,
  TutorialTopic
} from "./types";

// Global UI state. Every piece of mutable, module-wide state lives on this
// one object so all modules share (and can reassign) the same values.
type UiState = {
  appState: AppState;
  form: AliasForm;
  editForm: AliasForm | null;
  editingId: string | null;
  suggestionsExpanded: boolean;
  suggestionPage: number;
  aliasPage: number;
  aliasSearchQuery: string;
  aliasFilter: AliasFilter;
  selectedImportIds: Set<string>;
  importBusy: boolean;
  manualImportOpen: boolean;
  notice: string;
  error: string;
  messageDismissTimer: ReturnType<typeof setTimeout> | null;
  scheduledMessageKey: string;
  editError: string;
  importError: string;
  backupDialogMode: BackupDialogMode | null;
  backupCandidates: AliasEntry[];
  selectedBackupIds: Set<string>;
  backupFilePath: string;
  backupBusy: boolean;
  backupError: string;
  trashEntries: TrashEntry[];
  trashOpen: boolean;
  trashBusy: boolean;
  trashError: string;
  currentView: AppView;
  automations: Automation[];
  automationEditor: Automation | null;
  automationBusy: boolean;
  automationError: string;
  automationRun: AutomationRunState | null;
  automationSearchQuery: string;
  automationFilter: AutomationFilter;
  automationSuggestionsExpanded: boolean;
  automationSuggestionPage: number;
  terminalApps: TerminalApp[];
  terminalPickerAutomationId: string | null;
  terminalBusy: boolean;
  automationGroupPickerId: string | null;
  automationEditorGroupPickerOpen: boolean;
  scheduleEditorAutomationId: string | null;
  automationBackupDialogMode: BackupDialogMode | null;
  automationBackupCandidates: Automation[];
  selectedAutomationBackupIds: Set<string>;
  automationBackupFilePath: string;
  automationBackupBusy: boolean;
  automationBackupError: string;
  automationTrashEntries: AutomationTrashEntry[];
  automationTrashOpen: boolean;
  automationTrashBusy: boolean;
  automationTrashError: string;
  timedAutomations: TimedAutomation[];
  timedAutomationEditor: TimedAutomation | null;
  timedAutomationBusy: boolean;
  timedAutomationError: string;
  sunRegionOptions: SunRegionOption[];
  sunLocation: SunLocationSetting;
  appSettings: AppSettings;
  settingsBusy: boolean;
  settingsError: string;
  // Sync (only used when syncEnabled is on).
  syncStatus: SyncStatus | null;
  syncBusy: boolean;
  syncError: string;
  syncForm: { url: string; port: string; username: string; password: string };
  settingsReturnView: "aliases" | "automations";
  marketplaceReturnView: "aliases" | "automations";
  hotkeyEditorAutomationId: string | null;
  hotkeyDraft: string | null;
  hotkeyCaptureError: string;
  tutorialOpen: boolean;
  tutorialTopic: TutorialTopic | null;
  tutorialStep: number;
};

export const state: UiState = {
  // Global UI state. For this prototype we keep state in module-level variables
  // and re-render the app when larger UI structure changes.
  appState: {
  aliases: [],
  configFile: "~/.easyalias/config.json",
  aliasesFile: "~/.easyalias/aliases.zsh",
  sourceLine: "source ~/.easyalias/aliases.zsh",
  shellName: "zsh + Bash",
  shellConfigFile: "~/.zshrc, ~/.bash_profile and ~/.bashrc",
  shellSourcePresent: false,
  importCandidates: []
},
  form: { ...emptyForm },
  editForm: null,
  editingId: null,

  // Suggestions start collapsed so they do not compete with the main workflow.
  // The state remains stable across normal renders until the user toggles it.
  suggestionsExpanded: false,
  suggestionPage: 1,
  aliasPage: 1,

  // The search term is kept outside the persisted app state because it only
  // controls the current view. Matching is case-insensitive and covers both the
  // alias name and the complete generated shell command.
  aliasSearchQuery: "",

  // Filters are inferred from the generated command and action, so existing
  // backups stay compatible and aliases do not need manually assigned tags.
  aliasFilter: "all",

  // Import candidates are selected by default so the common first-run path is a
  // review followed by one confirmation, while every alias can still be excluded.
  selectedImportIds: new Set<string>(),
  importBusy: false,

  // A manual import can be closed without changing the first-start marker.
  // This also lets the shared modal adjust its heading and secondary action.
  manualImportOpen: false,
  notice: "",
  error: "",
  messageDismissTimer: null,
  scheduledMessageKey: "",
  editError: "",
  importError: "",

  // Backup import/export has its own modal state so it never interferes with the
  // first-start shell migration flow above.
  backupDialogMode: null,
  backupCandidates: [],
  selectedBackupIds: new Set<string>(),
  backupFilePath: "",
  backupBusy: false,
  backupError: "",

  // Deleted aliases remain recoverable for 30 days. Native builds persist these
  // entries in ~/.easyalias/trash.json; browser preview mirrors them locally.
  trashEntries: [],
  trashOpen: false,
  trashBusy: false,
  trashError: "",

  // Automations have their own view and storage. The editor keeps a detached
  // draft so cancelling never mutates a saved workflow.
  currentView: "aliases",
  automations: [],
  automationEditor: null,
  automationBusy: false,
  automationError: "",
  automationRun: null,
  automationSearchQuery: "",
  automationFilter: "all",
  automationSuggestionsExpanded: false,
  automationSuggestionPage: 1,
  terminalApps: [],
  terminalPickerAutomationId: null,
  terminalBusy: false,

  // Only one card's quick group-picker is open at a time; the editor's picker
  // is separate since it lives in its own modal.
  automationGroupPickerId: null,
  automationEditorGroupPickerOpen: false,

  // Only one card's quick schedule-picker is open at a time, same as the
  // group picker above.
  scheduleEditorAutomationId: null,

  // Automation backups deliberately use their own state and file format. This
  // prevents a workflow backup from being mistaken for an alias backup while
  // retaining the same selective export/import experience.
  automationBackupDialogMode: null,
  automationBackupCandidates: [],
  selectedAutomationBackupIds: new Set<string>(),
  automationBackupFilePath: "",
  automationBackupBusy: false,
  automationBackupError: "",

  // Deleted workflows use the same 30-day recovery model as aliases, but live
  // in their own file so alias and automation data can never be mixed.
  automationTrashEntries: [],
  automationTrashOpen: false,
  automationTrashBusy: false,
  automationTrashError: "",

  // Timed automations are their own small list within the placeholder view.
  // The editor keeps a detached draft, same pattern as the automation editor.
  timedAutomations: [],
  timedAutomationEditor: null,
  timedAutomationBusy: false,
  timedAutomationError: "",

  // Sunrise/sunset region list and the currently configured region are both
  // global (shared by every sunrise/sunset timed automation), loaded once at
  // startup and editable from inside the schedule modal.
  sunRegionOptions: [],
  sunLocation: { region: "" },

  // App-wide preferences (theme, hotkey behavior). Loaded from the backend at
  // startup; browser preview mirrors them in localStorage.
  appSettings: {
  theme: "system",
  hotkeyBehavior: "window",
  showSuggestions: true,
  autostart: false,
  keepMessages: false,
  largeUi: false,
  reduceMotion: false,
  confirmDeletes: false,
  syncEnabled: false,
  checkUpdates: true
},
  settingsBusy: false,
  settingsError: "",
  syncStatus: null,
  syncBusy: false,
  syncError: "",
  syncForm: { url: "", port: "8787", username: "", password: "" },

  // Where the "back" button in Settings returns to (whichever view opened it).
  settingsReturnView: "aliases",
  marketplaceReturnView: "aliases",

  // Only one automation card's hotkey-capture popover is open at a time, same
  // pattern as the group and schedule pickers above.
  hotkeyEditorAutomationId: null,

  // The accelerator captured in the open popover but not yet saved.
  hotkeyDraft: null,
  hotkeyCaptureError: "",
  tutorialOpen: false,
  tutorialTopic: null,
  tutorialStep: 0,
};

// Nine cards fill the three-column layout and keep every page the same height.
export const suggestionPageSize = 9;

// Workflow templates carry more information than alias suggestions, so six
// cards keep the expanded automation section compact and easy to scan.
export const automationSuggestionPageSize = 6;

// Keep long alias collections compact without changing their vertical layout.
// Favorites are sorted first across the full collection before pages are cut.
export const aliasPageSize = 7;
