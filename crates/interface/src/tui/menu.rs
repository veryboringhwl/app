use ratatui::text::Line;
use spicetify::commands::{Command, ConfigAction, DaemonAction, SyncTarget};
use spicetify::fl;

use super::nav;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Main,
    Category(usize),
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Activation {
    EnterCategory,
    RunAction(MenuAction),
}

#[derive(Debug, Clone)]
pub(crate) struct Details {
    pub(crate) title: String,
    pub(crate) description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuAction {
    Apply,
    Restore,
    Sync,
    Dev,
    Config,
    ConfigOpenFolder,
    DaemonStart,
    DaemonStop,
    DaemonStatus,
    PkgInstall,
    PkgUninstall,
    PkgEnable,
    SelfUpdate,
}

impl MenuAction {
    pub(crate) fn label(self) -> String {
        match self {
            Self::Apply => fl!("tui-mn-apply"),
            Self::Restore => fl!("tui-mn-restore"),
            Self::Sync => fl!("tui-mn-sync"),
            Self::Dev => fl!("tui-mn-dev"),
            Self::Config => fl!("tui-mn-config"),
            Self::ConfigOpenFolder => fl!("tui-mn-config-open-folder"),
            Self::DaemonStart => fl!("tui-mn-daemon-start"),
            Self::DaemonStop => fl!("tui-mn-daemon-stop"),
            Self::DaemonStatus => fl!("tui-mn-daemon-status"),
            Self::PkgInstall => fl!("tui-mn-pkg-install"),
            Self::PkgUninstall => fl!("tui-mn-pkg-uninstall"),
            Self::PkgEnable => fl!("tui-mn-pkg-enable"),
            Self::SelfUpdate => fl!("tui-mn-self-update"),
        }
    }

    pub(crate) fn description(self) -> String {
        match self {
            Self::Apply => fl!("tui-mn-apply-desc"),
            Self::Restore => fl!("tui-mn-restore-desc"),
            Self::Sync => fl!("tui-mn-sync-desc"),
            Self::Dev => fl!("tui-mn-dev-desc"),
            Self::Config => fl!("tui-mn-config-desc"),
            Self::ConfigOpenFolder => fl!("tui-mn-config-open-folder-desc"),
            Self::DaemonStart => fl!("tui-mn-daemon-start-desc"),
            Self::DaemonStop => fl!("tui-mn-daemon-stop-desc"),
            Self::DaemonStatus => fl!("tui-mn-daemon-status-desc"),
            Self::PkgInstall => fl!("tui-mn-pkg-install-desc"),
            Self::PkgUninstall => fl!("tui-mn-pkg-uninstall-desc"),
            Self::PkgEnable => fl!("tui-mn-pkg-enable-desc"),
            Self::SelfUpdate => fl!("tui-mn-self-update-desc"),
        }
    }

    pub(crate) fn into_command(self) -> Command {
        match self {
            Self::Apply => Command::Apply,
            Self::Restore => Command::Restore,
            Self::Sync => Command::Sync(SyncTarget::Auto),
            Self::Dev => Command::Dev,
            Self::Config => Command::Config(ConfigAction::Show),
            Self::ConfigOpenFolder => Command::Config(ConfigAction::OpenFolder),
            Self::DaemonStart => Command::Daemon(DaemonAction::Start),
            Self::DaemonStop => Command::Daemon(DaemonAction::Stop),
            Self::DaemonStatus => Command::Daemon(DaemonAction::Status),
            Self::PkgInstall | Self::PkgUninstall | Self::PkgEnable => {
                unreachable!("input actions are built by InputFlow")
            }
            Self::SelfUpdate => Command::SelfUpdate,
        }
    }

    pub(crate) fn needs_input(self) -> bool {
        matches!(self, Self::PkgInstall | Self::PkgUninstall | Self::PkgEnable)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CategoryId {
    Patching,
    Pkg,
    Config,
    Daemon,
    Update,
}

impl CategoryId {
    pub(crate) fn label(self) -> String {
        match self {
            Self::Patching => fl!("tui-mn-cat-patching"),
            Self::Pkg => fl!("tui-mn-cat-pkg"),
            Self::Config => fl!("tui-mn-cat-config"),
            Self::Daemon => fl!("tui-mn-cat-daemon"),
            Self::Update => fl!("tui-mn-cat-update"),
        }
    }

    pub(crate) fn description(self) -> String {
        match self {
            Self::Patching => fl!("tui-mn-cat-patching-desc"),
            Self::Pkg => fl!("tui-mn-cat-pkg-desc"),
            Self::Config => fl!("tui-mn-cat-config-desc"),
            Self::Daemon => fl!("tui-mn-cat-daemon-desc"),
            Self::Update => fl!("tui-mn-cat-update-desc"),
        }
    }
}

pub(crate) struct MenuCategory {
    pub(crate) id: CategoryId,
    pub(crate) actions: &'static [MenuAction],
}

pub(crate) const CATEGORIES: &[MenuCategory] = &[
    MenuCategory { id: CategoryId::Patching, actions: &[MenuAction::Apply, MenuAction::Restore] },
    MenuCategory {
        id: CategoryId::Pkg,
        actions: &[MenuAction::PkgInstall, MenuAction::PkgUninstall, MenuAction::PkgEnable],
    },
    MenuCategory {
        id: CategoryId::Config,
        actions: &[MenuAction::Config, MenuAction::ConfigOpenFolder, MenuAction::Dev],
    },
    MenuCategory {
        id: CategoryId::Daemon,
        actions: &[MenuAction::DaemonStart, MenuAction::DaemonStop, MenuAction::DaemonStatus],
    },
    MenuCategory { id: CategoryId::Update, actions: &[MenuAction::Sync, MenuAction::SelfUpdate] },
];

#[derive(Debug)]
pub(crate) struct MenuState {
    page: Page,
    index: usize,
    main_index: usize,
    scroll: usize,
    hover: Option<usize>,
    main_labels: Vec<String>,
    action_labels: Vec<Vec<String>>,
}

impl MenuState {
    pub(crate) fn new() -> Self {
        let main_labels = CATEGORIES.iter().map(|category| category.id.label()).collect();
        let action_labels = CATEGORIES
            .iter()
            .map(|category| category.actions.iter().map(|action| action.label()).collect())
            .collect();

        Self {
            page: Page::Main,
            index: 0,
            main_index: 0,
            scroll: 0,
            hover: None,
            main_labels,
            action_labels,
        }
    }

    pub(crate) fn page(&self) -> Page {
        self.page
    }

    pub(crate) fn item_count(&self) -> usize {
        self.labels().len()
    }

    pub(crate) fn labels(&self) -> &[String] {
        match self.page {
            Page::Main => &self.main_labels,
            Page::Category(index) => {
                self.action_labels.get(index).map_or(&[] as &[String], |labels| labels.as_slice())
            }
        }
    }

    pub(crate) fn max_label_width(&self) -> usize {
        self.labels().iter().map(|label| Line::from(label.as_str()).width()).max().unwrap_or(0)
    }

    pub(crate) fn active_index(&self, pointer_active: bool) -> usize {
        if pointer_active { self.hover.unwrap_or(self.index) } else { self.index }
    }

    pub(crate) fn details(&self, pointer_active: bool) -> Details {
        let index = self.active_index(pointer_active);
        match self.page {
            Page::Main => CATEGORIES.get(index).map_or_else(
                || Details { title: String::new(), description: String::new() },
                |category| Details {
                    title: category.id.label(),
                    description: category.id.description(),
                },
            ),
            Page::Category(category) => CATEGORIES
                .get(category)
                .and_then(|category| category.actions.get(index).copied())
                .map_or_else(
                    || Details { title: String::new(), description: String::new() },
                    |action| Details { title: action.label(), description: action.description() },
                ),
        }
    }

    pub(crate) fn on_mouse_hover(&mut self, index: Option<usize>) {
        self.hover = index;
    }

    pub(crate) fn move_by(&mut self, delta: isize) {
        self.index = nav::wrap(self.index, delta, self.item_count());
    }

    pub(crate) fn select(&mut self, index: usize) {
        self.index = index.min(self.item_count().saturating_sub(1));
    }

    pub(crate) fn select_first(&mut self) {
        self.index = 0;
        self.scroll = 0;
    }

    pub(crate) fn select_last(&mut self) {
        self.index = self.item_count().saturating_sub(1);
    }

    pub(crate) fn ensure_visible(&mut self, visible: usize) {
        nav::ensure_visible(self.index, &mut self.scroll, visible);
    }

    pub(crate) fn visible_range(&self, visible: usize) -> (usize, usize) {
        nav::visible_range(self.scroll, visible, self.item_count())
    }

    pub(crate) fn scroll_by(&mut self, delta: isize, visible: usize) {
        let max = self.item_count().saturating_sub(visible);
        if delta < 0 {
            self.scroll = self.scroll.saturating_sub(delta.unsigned_abs());
        } else {
            self.scroll = self.scroll.saturating_add(delta.unsigned_abs()).min(max);
        }
    }

    pub(crate) fn index_at_visible_row(&self, row: usize) -> Option<usize> {
        let index = self.scroll.saturating_add(row);
        (index < self.item_count()).then_some(index)
    }

    pub(crate) fn activate(&mut self) -> Option<Activation> {
        match self.page {
            Page::Main => {
                let category = CATEGORIES.get(self.index)?;
                if category.actions.is_empty() {
                    return None;
                }
                self.main_index = self.index;
                self.page = Page::Category(self.index);
                self.index = 0;
                self.scroll = 0;
                self.hover = None;
                Some(Activation::EnterCategory)
            }
            Page::Category(category) => {
                let action = CATEGORIES.get(category).and_then(|c| c.actions.get(self.index))?;
                Some(Activation::RunAction(*action))
            }
        }
    }

    pub(crate) fn go_back(&mut self) -> bool {
        match self.page {
            Page::Main => false,
            Page::Category(_) => {
                self.page = Page::Main;
                self.index = self.main_index;
                self.scroll = 0;
                self.hover = None;
                true
            }
        }
    }
}
