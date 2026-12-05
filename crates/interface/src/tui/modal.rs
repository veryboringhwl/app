use std::mem;

use spicetify::commands::{Command, PkgAction};
use spicetify::fl;
use spicetify::hooks::HookSet;

use super::{menu::MenuAction, nav};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModalKind {
    None,
    Quit,
    HookSelector,
    Input,
}

#[derive(Debug)]
pub(crate) enum Modal {
    None,
    Quit(QuitDialog),
    HookSelector(HookSelector),
    Input(InputFlow),
}

impl Modal {
    pub(crate) fn is_open(&self) -> bool {
        !matches!(self, Self::None)
    }

    pub(crate) fn take(&mut self) -> Self {
        mem::replace(self, Self::None)
    }

    pub(crate) fn kind(&self) -> ModalKind {
        match self {
            Self::None => ModalKind::None,
            Self::Quit(_) => ModalKind::Quit,
            Self::HookSelector(_) => ModalKind::HookSelector,
            Self::Input(_) => ModalKind::Input,
        }
    }
}

#[derive(Debug)]
pub(crate) struct QuitDialog {
    pub(crate) yes: bool,
}

impl QuitDialog {
    pub(crate) fn new() -> Self {
        Self { yes: true }
    }

    pub(crate) fn toggle(&mut self) {
        self.yes = !self.yes;
    }
}

#[derive(Debug)]
pub(crate) struct HookSelector {
    pub(crate) fetch_id: u64,
    pub(crate) sets: Vec<HookSet>,
    pub(crate) selected: usize,
    pub(crate) scroll: usize,
}

impl HookSelector {
    pub(crate) fn new(fetch_id: u64, sets: Vec<HookSet>) -> Self {
        Self { fetch_id, sets, selected: 0, scroll: 0 }
    }

    pub(crate) fn item_count(&self) -> usize {
        1 + self.sets.len()
    }

    pub(crate) fn labels(&self) -> Vec<String> {
        let mut labels = Vec::with_capacity(self.item_count());
        labels.push(fl!("tui-hook-auto"));
        labels.extend(self.sets.iter().map(HookSet::display_label));
        labels
    }

    pub(crate) fn selected_set(&self) -> Option<&HookSet> {
        self.selected.checked_sub(1).and_then(|index| self.sets.get(index))
    }

    pub(crate) fn is_auto_detect(&self) -> bool {
        self.selected == 0
    }

    pub(crate) fn move_by(&mut self, delta: isize, visible: usize) {
        self.selected = nav::wrap(self.selected, delta, self.item_count());
        self.ensure_visible(visible);
    }

    pub(crate) fn ensure_visible(&mut self, visible: usize) {
        nav::ensure_visible(self.selected, &mut self.scroll, visible);
    }

    pub(crate) fn visible_range(&self, visible: usize) -> (usize, usize) {
        nav::visible_range(self.scroll, visible, self.item_count())
    }
}

#[derive(Debug)]
pub(crate) enum InputFlow {
    Install { id: Option<String>, buffer: String },
    Uninstall { buffer: String },
    Enable { buffer: String },
}

impl InputFlow {
    pub(crate) fn for_action(action: MenuAction) -> Option<Self> {
        match action {
            MenuAction::PkgInstall => Some(Self::Install { id: None, buffer: String::new() }),
            MenuAction::PkgUninstall => Some(Self::Uninstall { buffer: String::new() }),
            MenuAction::PkgEnable => Some(Self::Enable { buffer: String::new() }),
            _ => None,
        }
    }

    pub(crate) fn action(&self) -> MenuAction {
        match self {
            Self::Install { .. } => MenuAction::PkgInstall,
            Self::Uninstall { .. } => MenuAction::PkgUninstall,
            Self::Enable { .. } => MenuAction::PkgEnable,
        }
    }

    pub(crate) fn prompt(&self) -> String {
        match self {
            Self::Install { id: None, .. } | Self::Uninstall { .. } | Self::Enable { .. } => {
                fl!("tui-input-module-id")
            }
            Self::Install { id: Some(_), .. } => fl!("tui-input-module-source"),
        }
    }

    pub(crate) fn buffer(&self) -> &str {
        match self {
            Self::Install { buffer, .. } | Self::Uninstall { buffer } | Self::Enable { buffer } => {
                buffer
            }
        }
    }

    pub(crate) fn buffer_mut(&mut self) -> &mut String {
        match self {
            Self::Install { buffer, .. } | Self::Uninstall { buffer } | Self::Enable { buffer } => {
                buffer
            }
        }
    }

    pub(crate) fn backspace(&mut self) {
        let _popped = self.buffer_mut().pop();
    }

    pub(crate) fn submit(&mut self) -> Option<(Command, String)> {
        if self.buffer().trim().is_empty() {
            return None;
        }

        match self {
            Self::Install { id, buffer } => {
                if id.is_none() {
                    *id = Some(mem::take(buffer));
                    None
                } else {
                    let source = mem::take(buffer);
                    let id = id.clone().expect("install id was set above");
                    Some((
                        Command::Pkg(PkgAction::InstallFromSource { id: id.clone(), source }),
                        format!("pkg install {id}"),
                    ))
                }
            }
            Self::Uninstall { buffer } => Some((
                Command::Pkg(PkgAction::Uninstall { id: mem::take(buffer), cascade: false }),
                MenuAction::PkgUninstall.label(),
            )),
            Self::Enable { buffer } => Some((
                Command::Pkg(PkgAction::Enable { id: mem::take(buffer) }),
                MenuAction::PkgEnable.label(),
            )),
        }
    }
}
